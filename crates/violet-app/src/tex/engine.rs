//! Local TeX builds are isolated from the project, the network and the user's home.
use crate::tiles::Tile;
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;
use violet_core::Rope;
use violet_editor::{Asset, Bitmap};

pub(crate) struct Pdf {
    pub path: PathBuf,
    pub pages: usize,
    _build: Option<TempDir>,
}

pub(crate) struct Rendered {
    pub image: Bitmap,
    pub points: (f32, f32),
}

fn tool(name: &str) -> Command {
    let mut command = Command::new("timeout");
    command.args([
        "-k",
        "2",
        "40",
        "prlimit",
        "--cpu=30",
        "--as=2147483648",
        "--fsize=134217728",
        "--",
        name,
    ]);
    command
        .env_remove("SYNCTEX_EDITOR")
        .env_remove("SYNCTEX_VIEWER")
        .env("LC_ALL", "C")
        .stdin(Stdio::null());
    #[cfg(target_os = "linux")]
    crate::graphics::restore(&mut command);
    command
}

fn output(command: &mut Command) -> Result<String> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut data = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .take(65537)
        .read_to_end(&mut data)?;
    ensure!(
        child.wait()?.success() && data.len() <= 65536,
        "PDF or SyncTeX tool failed"
    );
    Ok(String::from_utf8_lossy(&data).into_owned())
}

fn field<'a>(text: &'a str, key: &str) -> Result<&'a str> {
    text.lines()
        .find_map(|l| l.strip_prefix(key))
        .map(str::trim)
        .with_context(|| format!("Missing {key}"))
}

pub(super) fn diagnostic(line: &str) -> Option<(usize, String)> {
    let (_, rest) = line.split_once(".tex:")?;
    let (number, reason) = rest.split_once(':')?;
    Some((
        number.trim().parse().ok()?,
        reason.trim().chars().take(200).collect(),
    ))
}

impl Pdf {
    pub fn open(path: PathBuf) -> Result<Self> {
        ensure!(path.is_absolute() && path.is_file(), "Expected a local PDF");
        let info = output(tool("pdfinfo").arg(&path))?;
        let pages = field(&info, "Pages:")?.parse()?;
        ensure!(pages > 0, "Empty PDF");
        Ok(Self {
            path,
            pages,
            _build: None,
        })
    }

    pub fn compile(source: &Path, text: &Rope, engine: &str) -> Result<Self> {
        let mode = match engine {
            "xelatex" => "-xelatex",
            "lualatex" => "-lualatex",
            "pdflatex" => "-pdf",
            _ => bail!("Unknown TeX engine"),
        };
        let project = source
            .parent()
            .filter(|d| d.is_absolute() && d.parent().is_some())
            .context("Select a local TeX project")?;
        let build = tempfile::tempdir()?;
        let out = build.path().join("out");
        fs::create_dir(&out)?;
        let snapshot = build.path().join("main.tex");
        let mut input = std::io::BufWriter::new(fs::File::create(&snapshot)?);
        text.write_to(&mut input)?;
        input.into_inner()?;
        let log = build.path().join("build.log");
        let stdout = fs::File::create(&log)?;
        let mut cmd = tool("bwrap");
        cmd.args([
            "--unshare-all",
            "--die-with-parent",
            "--new-session",
            "--clearenv",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/bin",
            "/bin",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--setenv",
            "PATH",
            "/usr/bin:/bin",
            "--setenv",
            "HOME",
            "/tmp",
            "--setenv",
            "LC_ALL",
            "C.UTF-8",
            "--setenv",
            "openin_any",
            "p",
            "--setenv",
            "openout_any",
            "p",
        ]);
        for path in [
            "/etc/texmf",
            "/var/lib/texmf",
            "/etc/fonts",
            "/var/cache/fontconfig",
            "/etc/alternatives",
        ] {
            cmd.args(["--ro-bind-try", path, path]);
        }
        let status = cmd
            .arg("--ro-bind")
            .arg(project)
            .arg("/project")
            .arg("--bind")
            .arg(&out)
            .arg("/out")
            .arg("--ro-bind")
            .arg(&snapshot)
            .arg("/out/main.tex")
            .args([
                "--chdir",
                "/out",
                "--setenv",
                "TEXINPUTS",
                ".:/project:",
                "--setenv",
                "BIBINPUTS",
                "/project:",
                "--",
                "latexmk",
                "-norc",
                mode,
                "-no-shell-escape",
                "-synctex=1",
                "-file-line-error",
                "-halt-on-error",
                "-interaction=nonstopmode",
                "main.tex",
            ])
            .stderr(stdout.try_clone()?)
            .stdout(stdout)
            .status()?;
        if !status.success() {
            let mut reason = String::new();
            for line in BufReader::new(fs::File::open(log)?.take(2 << 20))
                .split(b'\n')
                .map_while(Result::ok)
            {
                let line = String::from_utf8_lossy(&line);
                if diagnostic(&line).is_some() {
                    bail!("{}", line.chars().take(240).collect::<String>())
                }
                if reason.is_empty()
                    || (!reason.starts_with('!')
                        && (line.starts_with('!') || line.contains("not found")))
                {
                    reason = line.chars().take(200).collect()
                }
            }
            bail!("TeX failed ({status}) {reason}")
        }
        let mut pdf = Self::open(out.join("main.pdf"))?;
        pdf._build = Some(build);
        Ok(pdf)
    }

    pub fn render(&self, page: usize, scale: u32) -> Result<Rendered> {
        ensure!((1..=self.pages).contains(&page), "Invalid page");
        let number = page.to_string();
        let pages = ["-f", &number, "-l", &number];
        let info = output(tool("pdfinfo").args(pages).arg(&self.path))?;
        let size = info
            .lines()
            .find_map(|s| s.split_once("size:"))
            .context("Missing PDF page size")?
            .1;
        let (w, h) = size.trim().split_once(" x ").context("Invalid page size")?;
        let points = (
            w.parse::<f32>()?,
            h.split_whitespace()
                .next()
                .context("Missing height")?
                .parse::<f32>()?,
        );
        ensure!(
            points.0.is_finite() && points.1.is_finite() && points.0 > 0. && points.1 > 0.,
            "Invalid PDF size"
        );
        let mut command = tool("pdftocairo");
        command
            .arg("-scale-to")
            .arg(scale.clamp(640, 2048).to_string());
        Ok(Rendered {
            image: self.raster(page, command)?,
            points,
        })
    }

    pub fn render_tile(&self, page: usize, tile: Tile) -> Result<Bitmap> {
        let mut command = tool("pdftocairo");
        for (axis, flags) in [["-scale-to-x", "-x", "-W"], ["-scale-to-y", "-y", "-H"]]
            .iter()
            .enumerate()
        {
            let extent = tile.page_size[axis];
            let origin = tile.origin[axis];
            let size = tile.size[axis];
            ensure!(
                (1..=8192).contains(&extent)
                    && (1..=2048).contains(&size)
                    && origin <= extent.saturating_sub(size)
                    && size <= extent,
                "Invalid PDF crop"
            );
            for (flag, v) in flags.iter().zip([extent, origin, size]) {
                command.arg(flag).arg(v.to_string());
            }
        }
        let image = self.raster(page, command)?;
        ensure!(
            [image.w as u32, image.h as u32] == tile.size,
            "Unexpected PDF crop size"
        );
        Ok(image)
    }

    fn raster(&self, page: usize, mut command: Command) -> Result<Bitmap> {
        ensure!((1..=self.pages).contains(&page), "Invalid page");
        let dir = tempfile::tempdir()?;
        let page = page.to_string();
        let status = command
            .args(["-f", &page, "-l", &page, "-singlefile", "-png"])
            .arg(&self.path)
            .arg(dir.path().join("page"))
            .stdout(Stdio::null())
            .status()?;
        ensure!(status.success(), "Cannot render PDF page");
        let asset = Asset::new(
            &violet_document::Media::Image("violet-current-image".into()),
            &dir.path().join("page.png"),
            false,
            0.,
        );
        asset.decode()
    }

    pub fn forward(&self, line: usize) -> Result<(usize, f32, f32)> {
        let info = output(
            tool("synctex")
                .args(["view", "-i", &format!("{line}:1:/out/main.tex"), "-o"])
                .arg(&self.path),
        )?;
        Ok((
            field(&info, "Page:")?.parse()?,
            field(&info, "x:")?.parse()?,
            field(&info, "y:")?.parse()?,
        ))
    }

    pub fn reverse(&self, page: usize, x: f32, y: f32) -> Result<usize> {
        let info = output(tool("synctex").args([
            "edit",
            "-o",
            &format!("{page}:{x}:{y}:{}", self.path.display()),
        ]))?;
        ensure!(
            Path::new(field(&info, "Input:")?).file_name() == Some("main.tex".as_ref()),
            "Position belongs to an included file"
        );
        Ok(field(&info, "Line:")?.parse()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires Linux user namespaces, TeX Live, latexmk, Poppler and SyncTeX"]
    fn typeset_round_trip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("paper.tex");
        let text = Rope::from_str(include_str!("../../../../docs/tex/paper.tex"));
        let pdf = Pdf::compile(&source, &text, "pdflatex")?;
        assert_eq!(pdf.pages, 2);
        let (page, x, y) = pdf.forward(9)?;
        assert_eq!(page, 2);
        assert_eq!(pdf.reverse(page, x, y)?, 9);
        assert!(pdf.render(page, 1024)?.image.h > 500.);
        let crop = Tile {
            page_size: [2896, 4096],
            origin: [384, 512],
            size: [640, 768],
        };
        let image = pdf.render_tile(page, crop)?;
        assert_eq!((image.w, image.h), (640., 768.));
        assert!(image.image.as_bytes(0).unwrap().iter().any(|v| *v < 128));
        let broken = Rope::from_str(
            "\\documentclass{article}\n\\begin{document}\n\\invalidcommand\n\\end{document}",
        );
        let error = Pdf::compile(&source, &broken, "pdflatex")
            .err()
            .context("Expected failure")?;
        assert_eq!(diagnostic(&error.to_string()).context(error)?.0, 3);
        assert_eq!(fs::read_dir(dir.path())?.count(), 0);
        Ok(())
    }
}
