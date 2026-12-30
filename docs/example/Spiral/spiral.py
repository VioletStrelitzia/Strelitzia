"""Generate a spiral with one dot per leaf."""

from math import cos, pi, sin, sqrt

PHI = (1 + sqrt(5)) / 2
GOLDEN_ANGLE = 2 * pi / PHI**2


def spiral(count, angle=GOLDEN_ANGLE):
    """Yield equally spaced radial areas."""
    for index in range(count):
        radius = sqrt(index + 0.5)
        theta = index * angle
        x = radius * cos(theta)
        y = radius * sin(theta)
        yield x, y


def export(count, path="leaves.csv"):
    with open(path, "w", encoding="utf-8") as f:
        f.write("x,y\n")
        for x, y in spiral(count):
            f.write(f"{x:.4f},{y:.4f}\n")


if __name__ == "__main__":
    export(240)
