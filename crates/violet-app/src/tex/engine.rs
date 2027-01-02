//! Local TeX builds are isolated from the project, the network and the user's home.
mod stream;
use super::surface::{PageImage, Rendered};
use crate::tiles::Tile;
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use tempfile::TempDir;
use violet_core::Rope;
use violet_editor::{Asset, Bitmap};
use violet_reader::pixels;
use violet_workspace::Cancel;

pub(crate) struct Pdf {
    pub path: PathBuf,
    pub pages: usize,
    _build: Option<TempDir>,
    pub(super) words: super::text::Words,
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

fn launch(command: &mut Command) -> Result<Child> {
    use std::os::unix::process::CommandExt;
    Ok(command
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?)
}

fn collect(child: Child, stop: &Cancel) -> Result<String> {
    stream::read_child(child, stop, |out| {
        let mut data = Vec::new();
        out.take(65537).read_to_end(&mut data)?;
        ensure!(data.len() <= 65536, "PDF or SyncTeX tool output too large");
        Ok(String::from_utf8_lossy(&data).into_owned())
    })
}

fn output(command: &mut Command) -> Result<String> {
    collect(launch(command)?, &Cancel::default())
}

#[derive(Clone, Copy)]
enum Target {
    Page(u32),
    Crop(Tile),
}

fn raster(
    path: &Path,
    page: usize,
    target: Target,
    compact: bool,
    stop: &Cancel,
) -> Result<PageImage> {
    ensure!(!stop.stopped(), "Cancelled");
    tracing::info!(work_pdf_decode = 1, "PDF raster request");
    // Both renderers use the media box, like pdftotext -bbox. Using -cropbox
    // on just one would displace existing selections and annotations.
    let command = |name: &str| {
        let mut cmd = tool(name);
        let n = page.to_string();
        cmd.args(["-q", "-f", &n, "-l", &n, "-singlefile"]);
        match target {
            Target::Page(scale) => {
                cmd.arg("-scale-to").arg(scale.to_string());
            }
            Target::Crop(tile) => {
                // Tile extents refer to the displayed axes. Splash otherwise
                // interchanges them on pages with /Rotate 90 or 270.
                if name == "pdftoppm" {
                    cmd.arg("-scale-dimension-before-rotation");
                }
                for (i, flags) in [["-scale-to-x", "-x", "-W"], ["-scale-to-y", "-y", "-H"]]
                    .iter()
                    .enumerate()
                {
                    for (flag, size) in
                        flags
                            .iter()
                            .zip([tile.page_size[i], tile.origin[i], tile.size[i]])
                    {
                        cmd.arg(flag).arg(size.to_string());
                    }
                }
            }
        }
        cmd
    };
    let expected = match target {
        Target::Page(_) => None,
        Target::Crop(tile) => Some(tile.size),
    };
    // Do not pass an output prefix: pdftoppm writes the single P6 frame to
    // stdout. Reap the process even if the pipe or header is malformed.
    if std::env::var_os("VIOLET_PDF_RENDERER").as_deref() != Some(std::ffi::OsStr::new("cairo"))
        && let Ok(frame) = stream::pipe(command("pdftoppm").arg(path), stop, |out| {
            let request = if compact {
                pixels::Request::Prefetch
            } else if Bitmap::gray_images() {
                pixels::Request::PreferGray
            } else {
                pixels::Request::Color
            };
            Ok(pixels::decode_surface(out, expected, request)?)
        })
    {
        return PageImage::from_frame(frame);
    }
    // Compatibility path for systems with just pdftocairo. The encoded
    // image is bounded and does not create a temporary file.
    let png = stream::pipe(
        command("pdftocairo").arg("-png").arg(path).arg("-"),
        stop,
        |out| {
            let mut bytes = Vec::new();
            out.take((32 << 20) + 1).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 32 << 20, "PDF raster too large");
            Ok(bytes)
        },
    )?;
    let image = Asset::new(
        &violet_document::Media::Image("page.png".into()),
        Path::new(""),
        false,
        0.,
    )
    .decode_bytes(&png)?;
    ensure!(
        expected.is_none_or(|size| size == [image.w as u32, image.h as u32]),
        "Unexpected PDF crop size"
    );
    Ok(PageImage::native(image, compact))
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
        Self::open_at(path, None, &Cancel::default()).map(|(doc, _)| doc)
    }

    // The saved page is already known. Let the two bounded system tools
    // overlap on the existing worker, with no extra Violet thread or daemon.
    pub fn open_at(
        path: PathBuf,
        first: Option<(usize, u32)>,
        stop: &Cancel,
    ) -> Result<(Self, super::InitialPage)> {
        ensure!(path.is_absolute() && path.is_file(), "Expected a local PDF");
        ensure!(!stop.stopped(), "Cancelled");
        let info = launch(tool("pdfinfo").arg(&path))?;
        let initial = first.filter(|(page, _)| *page > 0).map(|(page, scale)| {
            let started = std::time::Instant::now();
            let result = raster(
                &path,
                page,
                Target::Page(scale.clamp(640, 2048)),
                false,
                stop,
            )
            .map(|image| Rendered {
                image,
                points: (1., 1.),
                rebuild_us: started.elapsed().as_micros() as u64,
            })
            .map_err(|e| e.to_string());
            (page, result)
        });
        let info = collect(info, stop)?;
        let pages = field(&info, "Pages:")?.parse()?;
        ensure!(pages > 0, "Empty PDF");
        Ok((
            Self {
                path,
                pages,
                _build: None,
                words: Default::default(),
            },
            initial.filter(|(page, _)| (1..=pages).contains(page)),
        ))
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

    fn page_points(&self, page: usize) -> Result<(f32, f32)> {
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
        Ok(points)
    }

    pub fn render(
        &self,
        page: usize,
        scale: u32,
        compact: bool,
        stop: &Cancel,
    ) -> Result<Rendered> {
        ensure!((1..=self.pages).contains(&page), "Invalid page");
        // Standalone documents use normalized page coordinates throughout
        // (including notes). Only SyncTeX consumes physical point units.
        let points = if self._build.is_some() {
            self.page_points(page)?
        } else {
            (1., 1.)
        };
        let started = std::time::Instant::now();
        Ok(Rendered {
            image: raster(
                &self.path,
                page,
                Target::Page(scale.clamp(640, 2048)),
                compact,
                stop,
            )?,
            points,
            rebuild_us: started.elapsed().as_micros() as u64,
        })
    }

    pub fn render_tile(&self, page: usize, tile: Tile, stop: &Cancel) -> Result<Bitmap> {
        ensure!((1..=self.pages).contains(&page), "Invalid page");
        for i in 0..2 {
            ensure!(
                (1..=8192).contains(&tile.page_size[i])
                    && (1..=2048).contains(&tile.size[i])
                    && tile.origin[i].saturating_add(tile.size[i]) <= tile.page_size[i],
                "Invalid PDF crop"
            );
        }
        raster(&self.path, page, Target::Crop(tile), false, stop).map(PageImage::into_bitmap)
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
    #[ignore = "requires Poppler tools"]
    fn rotated_tiles_match_the_visible_page() -> Result<()> {
        use std::fmt::Write;
        // Four asymmetric quadrants expose a swapped target width/height
        // even if Poppler returned the requested tile dimensions.
        let paint = "1 0 0 rg 0 0 200 300 re f 0 1 0 rg 200 0 200 300 re f \
                     0 0 1 rg 0 300 200 300 re f 1 1 0 rg 200 300 200 300 re f \
                     0 g BT /F 20 Tf 260 120 Td (TEXT) Tj ET\n";
        let mut data = String::from("%PDF-1.5\n");
        let mut index = String::from("xref\n0 9\n0000000000 65535 f \n");
        let mut object = |id, body: &str| -> std::fmt::Result {
            writeln!(index, "{:010} 00000 n ", data.len())?;
            writeln!(data, "{id} 0 obj\n{body}\nendobj")
        };
        object(1, "<< /Type /Catalog /Pages 2 0 R >>")?;
        object(
            2,
            "<< /Type /Pages /Count 4 /Kids [3 0 R 4 0 R 5 0 R 6 0 R] >>",
        )?;
        for i in 0..4 {
            object(
                3 + i,
                &format!(
                    "<< /Type /Page /Parent 2 0 R /Contents 7 0 R /MediaBox [0 0 400 600] /CropBox [20 40 350 540] /Rotate {} /Resources << /Font << /F 8 0 R >> >> >>",
                    90 * i
                ),
            )?;
        }
        object(
            7,
            &format!("<< /Length {} >>\nstream\n{paint}endstream", paint.len()),
        )?;
        object(8, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")?;
        let offset = data.len();
        writeln!(
            data,
            "{index}trailer << /Size 9 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF"
        )?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("rotations.pdf");
        fs::write(&path, data)?;
        let (pdf, first) = Pdf::open_at(path, Some((2, 1200)), &Cancel::default())?;
        let (number, frame) = first.unwrap();
        assert_eq!(number, 2);
        assert_eq!(frame.unwrap().image.w, 1200.);
        let raw = output(
            tool("pdftotext")
                .args(["-q", "-bbox"])
                .arg(&pdf.path)
                .arg("-"),
        )?;
        let words = violet_reader::text::pages(&raw)?;
        assert_eq!(words.len(), 4);
        for page in 1..=4 {
            let base = pdf
                .render(page, 1200, false, &Cancel::default())?
                .image
                .into_bitmap();
            let (w, h) = (base.w as u32, base.h as u32);
            let [left, top] = [w / 2 - 100, h / 2 - 100];
            let tile = pdf.render_tile(
                page,
                Tile {
                    page_size: [w, h],
                    origin: [left, top],
                    size: [200, 200],
                },
                &Cancel::default(),
            )?;
            let rgb = |image: &Bitmap, x: u32, y: u32| {
                let index = image.w as usize * y as usize + x as usize;
                if let Some(gray) = Bitmap::gray_samples(&image.image) {
                    return [gray[index]; 3];
                }
                let i = 4 * index;
                let bytes = image.image.as_bytes(0).unwrap();
                [bytes[i], bytes[i + 1], bytes[i + 2]]
            };
            let layer = &words[page - 1];
            assert_eq!(layer.len(), 1);
            let word = &layer[0];
            let plane = violet_reader::text::WordPlane::infer(word.aspect, [base.w, base.h]);
            let [left_x, top_y, right, bottom] = plane.map(word.coords);
            let mut black = 0;
            for i in 0..(w as usize * h as usize) {
                let pixel = rgb(&base, i as u32 % w, i as u32 / w);
                if pixel.iter().all(|v| *v < 40) {
                    let x = (i % w as usize) as f32;
                    let y = (i / w as usize) as f32;
                    assert!(
                        x >= left_x * base.w - 2. && x <= right * base.w + 2.,
                        "word x, page {page}"
                    );
                    assert!(
                        y >= top_y * base.h - 2. && y <= bottom * base.h + 2.,
                        "word y, page {page}"
                    );
                    black += 1;
                }
            }
            assert!(black > 40, "no text at rotation {}", 90 * (page - 1));
            for x in [15, 185] {
                for y in [15, 185] {
                    assert_eq!(
                        rgb(&base, left + x, top + y),
                        rgb(&tile, x, y),
                        "page {page}"
                    );
                }
            }
        }
        Ok(())
    }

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
        assert!(pdf.render(page, 1024, false, &Cancel::default())?.image.h > 500.);
        let crop = Tile {
            page_size: [2896, 4096],
            origin: [384, 512],
            size: [640, 768],
        };
        let image = pdf.render_tile(page, crop, &Cancel::default())?;
        assert_eq!((image.w, image.h), (640., 768.));
        let data = Bitmap::gray_samples(&image.image)
            .or_else(|| image.image.as_bytes(0))
            .expect("valid tile");
        assert!(data.iter().any(|v| *v < 128));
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
