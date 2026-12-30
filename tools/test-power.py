"""Check the power profiles and logind subscriptions against a private test bus."""

import os
import subprocess
import tempfile
import time
from pathlib import Path

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

if "xvfb-run" not in os.environ.get("XAUTHORITY", "") or not __debug__:
    raise SystemExit("Use sh tools/smoke power with assertions enabled")
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
context = GLib.MainContext.default()
LOGIN = "org.freedesktop.login1"
POWER = "org.freedesktop.UPower.PowerProfiles"
PATH = "/org/freedesktop/UPower/PowerProfiles"
PROPS = "org.freedesktop.DBus.Properties"


class Profiles(dbus.service.Object):
    state = "balanced"
    reads = 0

    @dbus.service.method(PROPS, in_signature="ss", out_signature="v")
    def Get(self, interface, attribute):
        assert str(interface) == POWER and str(attribute) == "ActiveProfile"
        self.reads += 1
        return dbus.String(self.state, variant_level=1)

    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {"ActiveProfile": dbus.String(self.state, variant_level=1)}

    @dbus.service.signal(PROPS, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changes, removed):
        pass


class Login(dbus.service.Object):
    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {}

    @dbus.service.signal(LOGIN + ".Manager", signature="b")
    def PrepareForSleep(self, asleep):
        pass


def until(proc, check, label):
    start = time.monotonic()
    while time.monotonic() - start < 12:
        while context.pending():
            context.iteration(False)
        if check():
            return
        assert proc.poll() is None, label
        time.sleep(0.015)
    raise RuntimeError(label)


def test(binary, expected_connections):
    with tempfile.TemporaryDirectory(prefix="violet-power-") as tmp:
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=tmp,
            XDG_STATE_HOME=tmp,
            XDG_RUNTIME_DIR=tmp,
            VIOLET_TRACE="1",
            VK_DRIVER_FILES="/usr/share/vulkan/icd.d/lvp_icd.json",
        )
        env.pop("WAYLAND_DISPLAY", None)
        daemon = subprocess.Popen(
            ["/usr/bin/dbus-daemon", "--session", "--nofork", "--print-address=1"],
            stdout=subprocess.PIPE,
            text=True,
        )
        proc = None
        names = []
        try:
            private = daemon.stdout.readline().strip()
            assert private.startswith("unix:") and private != env.get("DBUS_SESSION_BUS_ADDRESS")
            # Only this subprocess gets the simulated system bus. Never send
            # signals, inspect matches or change settings on a real system bus.
            env["DBUS_SYSTEM_BUS_ADDRESS"] = private
            bus = dbus.bus.BusConnection(private)
            names = [dbus.service.BusName(interface, bus) for interface in [LOGIN, POWER]]
            login = Login(bus, "/org/freedesktop/login1")
            profiles = Profiles(bus, PATH)
            proxy = bus.get_object(
                "org.freedesktop.DBus", "/org/freedesktop/DBus", introspect=False
            )
            stats = dbus.Interface(proxy, "org.freedesktop.DBus.Debug.Stats")
            file = Path(tmp) / "fixture.md"
            file.write_text("文字和公式 $P(x,y)$")
            log = Path(tmp) / "app.log"
            with log.open("wb") as out:
                proc = subprocess.Popen(
                    [str(Path(binary).resolve()), str(file)],
                    env=env,
                    cwd=tmp,
                    stdout=out,
                    stderr=out,
                )
                until(
                    proc,
                    lambda: profiles.reads and "editor ready" in log.read_text(errors="replace"),
                    "missing profile or window",
                )
                rules = stats.GetAllMatchRules()
                pid = dbus.Interface(proxy, "org.freedesktop.DBus").GetConnectionUnixProcessID
                subscriptions = {
                    str(k): str(v) for k, v in rules.items() if int(pid(k)) == proc.pid
                }
                sleep = {k for k, r in subscriptions.items() if "PrepareForSleep" in r}
                energy = {k for k, r in subscriptions.items() if "PowerProfiles" in r}
                print(
                    "Bus subscriptions:",
                    len(sleep),
                    len(energy),
                    "connections",
                    len(subscriptions),
                    flush=True,
                )
                assert (
                    len(sleep) == 1
                    and len(energy) == 1
                    and len(sleep | energy) == expected_connections
                )
                login.PrepareForSleep(True)
                login.PrepareForSleep(False)
                for mode in ["power-saver", "balanced", "performance"]:
                    start = profiles.reads
                    profiles.state = mode
                    profiles.PropertiesChanged(
                        POWER, {"ActiveProfile": dbus.String(mode, variant_level=1)}, []
                    )
                    until(
                        proc,
                        lambda previous=start: profiles.reads > previous,
                        "profile change did not trigger read",
                    )
                win = subprocess.check_output(
                    ["xdotool", "search", "--onlyvisible", "--name", "^(Violet|Strelitzia)$"],
                    text=True,
                ).splitlines()[0]
                subprocess.run(
                    [
                        "xdotool",
                        "windowfocus",
                        win,
                        "key",
                        "ctrl+Home",
                        "key",
                        "x",
                        "key",
                        "ctrl+s",
                    ],
                    check=True,
                )
                until(
                    proc,
                    lambda: file.read_text().startswith("x"),
                    "editor did not save after wake",
                )
                print(
                    "PASS registered both subscriptions, notified sleep/wake, 3 profile changes, edit and save"
                )
        finally:
            if proc and proc.poll() is None:
                proc.terminate()
                proc.wait(5)
            names.clear()
            daemon.terminate()
            daemon.wait(5)


if __name__ == "__main__":
    binary = Path(os.environ.get("VIOLET_BINARY", "target/release/violet")).resolve(strict=True)
    test(binary, int(os.environ.get("VIOLET_EXPECT_BUSES", "1")))
