use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use resvg::{tiny_skia, usvg};
use xshell::{Shell, cmd};

/// Build and packaging tasks for Patchbay.
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Assemble dist/Patchbay.app from the release binaries.
    Bundle,
    /// Package dist/Patchbay.app as a drag-to-Applications disk image.
    Dmg,
    /// Generate patchbay.svg, AppIcon.icns and the menu bar PNGs from
    /// assets/icon sources.
    Icons,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let sh = Shell::new()?;
    sh.change_dir(root());
    match cli.task {
        Task::Bundle => bundle(&sh).map(drop),
        Task::Dmg => dmg(&sh),
        Task::Icons => icons(&sh),
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the workspace root")
        .to_path_buf()
}

fn cargo_version(sh: &Shell) -> Result<String> {
    let pkgid = cmd!(sh, "cargo pkgid -p patchbay-gui").read()?;
    pkgid
        .rsplit(['#', '@'])
        .next()
        .context("parsing cargo pkgid")
        .map(str::to_owned)
}

const PLIST_TEMPLATE: &str = "platform/macos/Info.plist";

/// The GUI looks for the CLI beside its own executable, so both live in
/// Contents/MacOS.
fn bundle(sh: &Shell) -> Result<()> {
    cmd!(
        sh,
        "cargo build --release --locked -p patchbay-gui -p patchbay-cli"
    )
    .run()?;

    let version = cargo_version(sh)?;
    let app = root().join("dist/Patchbay.app");
    let contents = app.join("Contents");
    sh.remove_path(&app)?;
    let macos = sh.create_dir(contents.join("MacOS"))?;
    sh.copy_file("target/release/patchbay-gui", &macos)?;
    sh.copy_file("target/release/patchbay", &macos)?;
    let resources = sh.create_dir(contents.join("Resources"))?;
    sh.copy_file("assets/icon/AppIcon.icns", resources)?;

    let plist = contents.join("Info.plist");
    sh.copy_file(PLIST_TEMPLATE, &plist)?;
    for key in ["CFBundleShortVersionString", "CFBundleVersion"] {
        cmd!(sh, "plutil -replace {key} -string {version} {plist}")
            .quiet()
            .run()?;
    }
    // Ad-hoc, to seal Info.plist and Resources. Nested code first; the bundle
    // signature covers the main executable.
    cmd!(sh, "codesign --force --sign - {contents}/MacOS/patchbay")
        .quiet()
        .run()?;
    cmd!(sh, "codesign --force --sign - {app}").quiet().run()?;
    println!("wrote {} ({version})", app.display());
    Ok(())
}

fn dmg(sh: &Shell) -> Result<()> {
    let app = root().join("dist/Patchbay.app");
    let version = cmd!(
        sh,
        "plutil -extract CFBundleShortVersionString raw {app}/Contents/Info.plist"
    )
    .read()?;
    let dmg = root().join(format!("dist/Patchbay-{version}.dmg"));

    let staging = sh.create_temp_dir()?;
    let staging = staging.path();
    cmd!(sh, "ditto {app} {staging}/Patchbay.app").run()?;
    cmd!(sh, "ln -s /Applications {staging}/Applications").run()?;
    sh.remove_path(&dmg)?;
    cmd!(
        sh,
        "diskutil image create from --volumeName Patchbay --format ULMO {staging} {dmg}"
    )
    .run()?;
    println!("wrote {}", dmg.display());
    Ok(())
}

/// The tile: a continuous-corner square, radius 36 on the 160-unit design
/// grid. See assets/icon/README.md for the geometry.
const TILE: &str = "M102.4 0 c20.16 0 30.24 0 37.94 3.92 a36 36 0 0 1 15.73 15.73 c3.92 7.7 3.92 17.78 3.92 37.94 L160 102.4 c0 20.16 0 30.24 -3.92 37.94 a36 36 0 0 1 -15.73 15.73 c-7.7 3.92 -17.78 3.92 -37.94 3.92 L57.6 160 c-20.16 0 -30.24 0 -37.94 -3.92 a36 36 0 0 1 -15.73 -15.73 c-3.92 -7.7 -3.92 -17.78 -3.92 -37.94 L0 57.6 c0 -20.16 0 -30.24 3.92 -37.94 a36 36 0 0 1 15.73 -15.73 c7.7 -3.92 17.78 -3.92 37.94 -3.92 Z";
const TILE_FILL: &str = "#ecdcc9";

fn icons(sh: &Shell) -> Result<()> {
    let dir = root().join("assets/icon");
    let artwork = placed_artwork(&dir.join("patchbay-artwork.svg"))?;
    let app_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <defs>
    <filter id="tile-shadow" filterUnits="userSpaceOnUse" x="-20" y="-20" width="200" height="210">
      <feDropShadow dx="0" dy="2" stdDeviation="2" flood-color="#000000" flood-opacity="0.28"/>
    </filter>
  </defs>
  <g transform="translate(100 100) scale(5.15)">
    <path fill="{TILE_FILL}" filter="url(#tile-shadow)" d="{TILE}"/>
{artwork}
  </g>
</svg>
"##
    );
    let mark_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 160 160">
  <path fill="{TILE_FILL}" d="{TILE}"/>
{artwork}
</svg>
"##
    );
    sh.write_file(dir.join("patchbay.svg"), &mark_svg)?;

    let app = parse_svg(&app_svg)?;
    let work = sh.create_temp_dir()?;
    let iconset = work.path().join("AppIcon.iconset");
    fs::create_dir(&iconset)?;
    for size in [16, 32, 128, 256, 512] {
        let name = format!("icon_{size}x{size}");
        render_png(&app, size, size, &iconset.join(format!("{name}.png")))?;
        render_png(
            &app,
            size * 2,
            size * 2,
            &iconset.join(format!("{name}@2x.png")),
        )?;
    }
    let icns = dir.join("AppIcon.icns");
    cmd!(sh, "iconutil -c icns -o {icns} {iconset}")
        .quiet()
        .run()?;
    println!("wrote patchbay.svg, {}", icns.display());

    let mut glyphs: Vec<PathBuf> = fs::read_dir(&dir)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                name.starts_with("menubar-") && name.ends_with(".svg")
            })
        })
        .collect();
    glyphs.sort();
    for glyph in glyphs {
        let name = glyph.file_stem().unwrap().to_string_lossy().into_owned();
        let tree = parse_svg(&fs::read_to_string(&glyph)?)?;
        let size = tree.size();
        let (width, height) = (size.width() as u32, size.height() as u32);
        render_png(&tree, width, height, &dir.join(format!("{name}.png")))?;
        render_png(
            &tree,
            width * 2,
            height * 2,
            &dir.join(format!("{name}@2x.png")),
        )?;
        println!("wrote {name}.png, {name}@2x.png");
    }
    Ok(())
}

/// The artwork's markup without its `<svg>` wrapper and comments, indented for
/// the generated files.
fn artwork_markup(path: &Path) -> Result<String> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let open = text.find("<svg").context("artwork has no root tag")?;
    let open_end = open + text[open..].find('>').context("root tag not closed")? + 1;
    let close = text.rfind("</svg>").context("artwork has no closing tag")?;
    anyhow::ensure!(close > open_end, "artwork root is not wrapped");
    Ok(text[open_end..close]
        .trim_start_matches('\n')
        .lines()
        .filter(|line| !line.trim_start().starts_with("<!--"))
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// The artwork wrapped in the 1.1x enlargement around the tile center, as
/// placed inside the tile group of the generated icons.
fn placed_artwork(path: &Path) -> Result<String> {
    Ok(format!(
        "    <g transform=\"matrix(1.1 0 0 1.1 -8 -8)\">\n{}\n    </g>",
        artwork_markup(path)?
    ))
}

fn parse_svg(svg: &str) -> Result<usvg::Tree> {
    Ok(usvg::Tree::from_str(svg, &usvg::Options::default())?)
}

fn render_png(tree: &usvg::Tree, width: u32, height: u32, out: &Path) -> Result<()> {
    let mut pixmap = tiny_skia::Pixmap::new(width, height).context("allocating a pixmap")?;
    let size = tree.size();
    let scale = tiny_skia::Transform::from_scale(
        width as f32 / size.width(),
        height as f32 / size.height(),
    );
    resvg::render(tree, scale, &mut pixmap.as_mut());
    pixmap
        .save_png(out)
        .with_context(|| format!("writing {}", out.display()))
}
