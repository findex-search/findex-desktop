//! `findex-search --screenshots <dir>` (feature `shots`): renders every window with fixture data
//! through Slint's software renderer into PNGs, dark and light, for visual checks without a
//! display or a Server.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize, Rgb8Pixel};

use crate::api::{Counts, Hit, Page, PropValue, Properties, SourceDevice, SourceVolume, Sources};
use crate::app::{App, Msg, with_app};
use crate::config::Config;
use crate::prefs::{Bookmark, UserFilter};
use crate::thumbs::Done;
use crate::worker::Response;

type Windows = Rc<RefCell<Vec<Rc<MinimalSoftwareWindow>>>>;

struct Shots {
    windows: Windows,
    start: Instant,
}

impl Platform for Shots {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        self.windows.borrow_mut().push(Rc::clone(&w));
        Ok(w)
    }

    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }
}

/// Renders the scenes into `dir`.
///
/// # Errors
/// The platform can't be set or a PNG can't be written.
pub fn run(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let windows: Windows = Rc::default();
    slint::platform::set_platform(Box::new(Shots {
        windows: Rc::clone(&windows),
        start: Instant::now(),
    }))
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let config = Config {
        server: "https://findex.example/".into(),
        token: "fdx_fixture".into(),
        path_formats: vec![
            crate::pathfmt::preset(),
            crate::pathfmt::PathFormat {
                name: "NAS share".into(),
                device: "nas".into(),
                pattern: "^/mnt/disk5/(.*)".into(),
                replacement: r"\\nas\share\$1".into(),
                separator: crate::pathfmt::Separator::Backslash,
                mount: String::new(),
            },
        ],
        ..Config::default()
    };
    let tmp = std::env::temp_dir().join(format!("findex-shots-{}.json", std::process::id()));
    App::install(tmp, config)?;
    let w = |i: usize| windows.borrow().get(i).cloned();
    let (Some(main), Some(props), Some(help), Some(formats)) = (w(0), w(1), w(2), w(3)) else {
        anyhow::bail!("windows missing");
    };
    with_app(|a| {
        a.start(false);
        a.handle(Msg::Search(response(2000, 1)));
        a.handle(Msg::Tree(crate::locations::location_tree(
            &sources_fixture().devices,
        )));
        a.handle(Msg::Prefs(bookmarks(), filters()));
    });
    for (scheme, tag) in [(1, "dark"), (2, "light")] {
        with_app(move |a| {
            a.ui.invoke_set_scheme(scheme);
            a.props_ui.invoke_set_scheme(scheme);
            a.help_ui.invoke_set_scheme(scheme);
            a.formats_ui.invoke_set_scheme(scheme);
            a.ui.set_selected(3);
        });
        snap(&main, 1280, 760, &dir.join(format!("main-{tag}.png")))?;
        // Right-click a Result: its menu.
        // Row 4 is on the nas: its menu offers "Copy as …".
        click(&main, 400.0, 88.0 + 30.0 * 4.5, PointerEventButton::Right);
        snap(&main, 1280, 760, &dir.join(format!("menu-{tag}.png")))?;
        click(&main, 640.0, 745.0, PointerEventButton::Left);
        // Grid with thumbnails.
        with_app(|a| {
            if let Some(s) = &mut a.session {
                s.set_grid(&a.ui, true);
                s.on_visible(&a.ui, 0, 40);
                for i in 0..40 {
                    if let Some(h) = s.hits.get(i)
                        && crate::thumbs::has_thumbnail(&h)
                    {
                        s.thumb(Done {
                            key: h.id.clone(),
                            pixels: Some(gradient(i)),
                            later: false,
                        });
                    }
                }
            }
        });
        snap(&main, 1280, 760, &dir.join(format!("grid-{tag}.png")))?;
        with_app(|a| {
            if let Some(s) = &mut a.session {
                s.set_grid(&a.ui, false);
            }
            a.new_dialog(crate::sidebar::Dialog::NewFilter);
            a.ui.set_dialog_a("Design".into());
        });
        snap(&main, 1100, 700, &dir.join(format!("dialog-{tag}.png")))?;
        with_app(|a| a.ui.set_dialog_open(false));
        // A narrow window: everything must still fit.
        snap(&main, 640, 400, &dir.join(format!("narrow-{tag}.png")))?;

        // Properties of each Location level: all, a Device, an Index Root (item indexes as in
        // the sidebar: 0 all, 1 laptop, 2 C:\, 3 D:\Games, 4 D:\Media, 5 nas, 6 phone).
        for (index, level) in [(0, "all"), (1, "device"), (3, "root")] {
            // Right-click the Location item: its menu.
            if index == 1 {
                // Back to full size first (the narrow shot hid the sidebar).
                snap(&main, 1280, 760, &dir.join(format!("main-{tag}.png")))?;
                click(&main, 80.0, 491.0, PointerEventButton::Right);
                snap(
                    &main,
                    1280,
                    760,
                    &dir.join(format!("location-menu-{tag}.png")),
                )?;
                click(&main, 640.0, 745.0, PointerEventButton::Left);
            }
            with_app(move |a| {
                a.show_properties(index);
                a.sources_loaded(Ok(sources_fixture()));
            });
            snap(
                &props,
                480,
                560,
                &dir.join(format!("props-{level}-{tag}.png")),
            )?;
        }
        // The root page in a short window: it scrolls.
        snap(
            &props,
            360,
            320,
            &dir.join(format!("props-small-{tag}.png")),
        )?;
        // A device: drill into its second Volume and untick "In search" (pending until Apply).
        with_app(|a| {
            a.show_properties(1);
            a.sources_loaded(Ok(sources_fixture()));
            a.props_ui.set_device_index(0);
            a.props_ui.set_volume_index(1);
            a.toggle_volume(0, 1, false);
        });
        snap(
            &props,
            480,
            560,
            &dir.join(format!("props-volume-{tag}.png")),
        )?;
        // Right-click a row (Temperature): the copy menu.
        click(&props, 200.0, 246.0, PointerEventButton::Right);
        snap(
            &props,
            480,
            560,
            &dir.join(format!("props-copy-menu-{tag}.png")),
        )?;
        click(&props, 240.0, 20.0, PointerEventButton::Left);
        // The narrowest dialog: the tabs wrap into more rows, none cut off.
        snap(
            &props,
            340,
            560,
            &dir.join(format!("props-volume-narrow-{tag}.png")),
        )?;
        // Each property tab of the same Volume (indexes as in its tab bar).
        for (tab, name) in [(1, "partition"), (2, "disk"), (3, "smart"), (4, "nvme")] {
            with_app(move |a| a.props_ui.set_tab(tab));
            snap(
                &props,
                480,
                560,
                &dir.join(format!("props-volume-{name}-{tag}.png")),
            )?;
        }
        with_app(|a| a.props_ui.set_tab(0));
        with_app(|a| {
            a.props_ui.set_device_index(-1);
            a.props_ui.set_volume_index(-1);
        });
        snap(
            &props,
            480,
            560,
            &dir.join(format!("props-pending-{tag}.png")),
        )?;
        with_app(|a| {
            a.ui.set_selected(4);
            a.show_formats();
        });
        snap(
            &formats,
            860,
            600,
            &dir.join(format!("formats-simple-{tag}.png")),
        )?;
        with_app(|a| a.select_format(1));
        snap(
            &formats,
            860,
            600,
            &dir.join(format!("formats-advanced-{tag}.png")),
        )?;
        with_app(|a| {
            a.formats_ui.set_pattern("^/mnt/(disk5".into());
            a.format_edited();
        });
        snap(
            &formats,
            860,
            600,
            &dir.join(format!("formats-error-{tag}.png")),
        )?;
        with_app(|a| {
            a.formats_ui.set_pattern("^/mnt/disk5/(.*)".into());
            a.format_edited();
            a.select_format(0);
        });
        with_app(|a| a.show_help());
        snap(&help, 780, 660, &dir.join(format!("help-{tag}.png")))?;
    }
    with_app(|a| a.logout("wrong user name or password"));
    for (scheme, tag) in [(1, "dark"), (2, "light")] {
        with_app(move |a| a.ui.invoke_set_scheme(scheme));
        snap(&main, 1100, 700, &dir.join(format!("login-{tag}.png")))?;
    }
    Ok(())
}

fn click(w: &MinimalSoftwareWindow, x: f32, y: f32, button: PointerEventButton) {
    let position = LogicalPosition::new(x, y);
    w.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    w.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    w.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
}

fn snap(w: &MinimalSoftwareWindow, width: u32, height: u32, path: &Path) -> anyhow::Result<()> {
    w.window().set_size(PhysicalSize::new(width, height));
    // A few passes so layouts, timers and changed-callbacks settle.
    for _ in 0..4 {
        slint::platform::update_timers_and_animations();
        w.request_redraw();
        let mut sink = vec![Rgb8Pixel::default(); (width * height) as usize];
        w.draw_if_needed(|r| {
            r.render(&mut sink, width as usize);
        });
        std::thread::sleep(Duration::from_millis(30));
    }
    let mut buf = vec![Rgb8Pixel::default(); (width * height) as usize];
    w.request_redraw();
    w.draw_if_needed(|r| {
        r.render(&mut buf, width as usize);
    });
    let raw: Vec<u8> = buf.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    let img = image::RgbImage::from_raw(width, height, raw)
        .ok_or_else(|| anyhow::anyhow!("bad buffer size"))?;
    img.save(path)?;
    println!("{}", path.display());
    Ok(())
}

fn gradient(seed: usize) -> crate::thumbs::Pixels {
    let (w, h) = (240u32, 160u32);
    let mut px = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, h);
    let hue = u8::try_from(seed * 37 % 200).unwrap_or(0);
    for (i, p) in px.make_mut_slice().iter_mut().enumerate() {
        let x = u32::try_from(i).unwrap_or(0) % w;
        let y = u32::try_from(i).unwrap_or(0) / w;
        *p = slint::Rgba8Pixel {
            r: hue.saturating_add(u8::try_from(x / 4).unwrap_or(0)),
            g: u8::try_from(80 + y / 2).unwrap_or(0),
            b: 255u8.saturating_sub(hue),
            a: 255,
        };
    }
    px
}

const NAMES: &[&str] = &[
    "Holiday 2024",
    "IMG_2041.jpg",
    "Quarterly report final.docx",
    "invoice-0042.pdf",
    "Projects",
    "theme-song.mp3",
    "screenshot 2026-11-30 at 10.12.55.png",
    "setup.exe",
    "notes.md",
    "a very long file name that goes on and on to test how the table elides long names.txt",
    "backup.tar.gz",
    "DSC_0001.JPG",
    "Cargo.toml",
    "wallpaper.webp",
    "holiday.mp4",
];

fn hit(i: usize) -> Hit {
    let name = NAMES[i % NAMES.len()];
    let (device, parent, vol) = match i % 3 {
        0 => (
            "laptop",
            format!(r"C:\Users\alex\Documents\Folder {}", i / 3),
            Some(r"\\?\Volume{0a1b2c3d-0000-4000-8000-000000000001}\Users\alex".to_owned()),
        ),
        1 => (
            "nas",
            format!("/mnt/disk5/media/Videos/set-{}", i / 3),
            None,
        ),
        _ => ("phone", "/storage/emulated/0/DCIM/Camera".to_owned(), None),
    };
    let folder = !name.contains('.');
    let size = (!folder).then_some(i64::try_from(i * 7919 * 1031 % 9_000_000_000).unwrap_or(0));
    Hit {
        id: vec![1, 2, i64::try_from(i).unwrap_or(0)],
        name: name.to_owned(),
        parent_path: parent,
        device: device.to_owned(),
        folder,
        size,
        date_modified_ns: Some(
            1_765_000_000_000_000_000 + i64::try_from(i).unwrap_or(0) * 3_600_000_000_000,
        ),
        availability: if device == "phone" {
            "offline"
        } else {
            "online"
        }
        .into(),
        volume_parent_path: vol,
    }
}

fn response(n: usize, generation: u64) -> Response {
    let results: Vec<Hit> = (0..n.min(500)).map(hit).collect();
    Response {
        generation,
        append: false,
        page: Ok(Page {
            total: n as u64,
            results,
            matched: Counts {
                items: n as u64,
                folders: 120,
                size: 734_003_200_000,
            },
            indexed: Counts {
                items: 3_097_849,
                folders: 210_311,
                size: 9_100_000_000_000,
            },
        }),
        unauthorized: false,
        millis: 14,
    }
}

fn bookmarks() -> Vec<Bookmark> {
    vec![
        Bookmark {
            name: "Big videos".into(),
            query: "size:>1gb".into(),
            filter: "video:".into(),
            location: String::new(),
        },
        Bookmark {
            name: "Phone photos".into(),
            query: String::new(),
            filter: "image:".into(),
            location: "device:phone".into(),
        },
    ]
}

fn filters() -> Vec<UserFilter> {
    vec![UserFilter {
        name: "Design".into(),
        search: "ext:psd;ai;fig".into(),
    }]
}

/// Sample Volume Properties of an `NVMe` drive (made-up values, no real hardware).
fn disk(total: i64, free: i64, model: &str, passed: bool) -> Properties {
    let text = |s: &str| PropValue::Text(s.into());
    let props: Properties = [
        ("partition.label", text("Data")),
        ("partition.total_bytes", PropValue::Int(total)),
        ("partition.free_bytes", PropValue::Int(free)),
        ("partition.style", text("gpt")),
        ("partition.number", PropValue::Int(3)),
        ("partition.offset_bytes", PropValue::Int(290_455_552)),
        (
            "partition.type_guid",
            text("ebd0a0a2-b9e5-4433-87c0-68b6b72699c7"),
        ),
        ("fs.cluster_bytes", PropValue::Int(4096)),
        ("fs.serial", PropValue::Int(0x1234_abcd)),
        ("fs.ntfs.version_major", PropValue::Int(3)),
        ("fs.ntfs.version_minor", PropValue::Int(1)),
        ("fs.ntfs.mft_bytes", PropValue::Int(1_610_612_736)),
        ("disk.model", text(model)),
        ("disk.serial", text("S0000000000X")),
        ("disk.firmware", text("1.0")),
        ("disk.bus", text("nvme")),
        ("disk.rotational", PropValue::Flag(false)),
        ("disk.trim", PropValue::Flag(true)),
        ("disk.temperature_c", PropValue::Float(40.9)),
        ("smart.passed", PropValue::Flag(passed)),
        ("smart.power_on_hours", PropValue::Int(12_034)),
        ("smart.power_cycle_count", PropValue::Int(812)),
        (
            "smart.005_reallocated_sector_ct.normalized",
            PropValue::Int(100),
        ),
        ("smart.005_reallocated_sector_ct.worst", PropValue::Int(100)),
        (
            "smart.005_reallocated_sector_ct.threshold",
            PropValue::Int(10),
        ),
        ("smart.005_reallocated_sector_ct.raw", PropValue::Int(0)),
        ("smart.009_power_on_hours.normalized", PropValue::Int(97)),
        ("smart.009_power_on_hours.worst", PropValue::Int(97)),
        ("smart.009_power_on_hours.threshold", PropValue::Int(0)),
        ("smart.009_power_on_hours.raw", PropValue::Int(12_034)),
        (
            "smart.194_temperature_celsius.normalized",
            PropValue::Int(59),
        ),
        ("smart.194_temperature_celsius.worst", PropValue::Int(45)),
        ("smart.194_temperature_celsius.threshold", PropValue::Int(0)),
        ("smart.194_temperature_celsius.raw", PropValue::Int(41)),
        (
            "smart.197_current_pending_sector.normalized",
            PropValue::Int(100),
        ),
        (
            "smart.197_current_pending_sector.worst",
            PropValue::Int(100),
        ),
        (
            "smart.197_current_pending_sector.threshold",
            PropValue::Int(0),
        ),
        ("smart.197_current_pending_sector.raw", PropValue::Int(0)),
        ("nvme.percentage_used_pct", PropValue::Int(3)),
        ("nvme.available_spare_pct", PropValue::Int(100)),
        ("nvme.media_errors_count", PropValue::Int(0)),
        (
            "nvme.data_written_bytes",
            PropValue::Int(48_230_000_000_000),
        ),
        ("nvme.unsafe_shutdowns_count", PropValue::Int(41)),
        ("x.example.health_note", text("checked")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    props
}

/// `props` with the Agent's `volume.display_name`.
fn named(mut props: Properties, name: &str) -> Properties {
    props.insert("volume.display_name".into(), PropValue::Text(name.into()));
    props
}

fn sources_fixture() -> Sources {
    let vol =
        |id: i64, mount: &str, roots: &[&str], d: Option<Properties>, hidden: bool| SourceVolume {
            volume_id: id,
            mount_point: mount.into(),
            index_roots: roots.iter().map(|r| (*r).to_owned()).collect(),
            filesystem: Some("NTFS".into()),
            items: 1_234_567,
            folders: 80_000,
            size: 512_000_000_000,
            hidden,
            properties: d.unwrap_or_default(),
            last_synced_ns: None,
        };
    let now = Some(1_765_400_000_000_000_000);
    Sources {
        admin: true,
        devices: vec![
            SourceDevice {
                id: 1,
                name: "laptop".into(),
                owner: "alex".into(),
                state: "online".into(),
                rate_bps: None,
                last_seen_ns: now,
                last_synced_ns: now,
                volumes: vec![
                    vol(
                        1,
                        r"C:\",
                        &[r"\\?\C:\"],
                        Some(named(
                            disk(1_000_000_000_000, 310_000_000_000, "Example NVMe 1TB", true),
                            "Data (C:)",
                        )),
                        false,
                    ),
                    vol(
                        2,
                        r"D:\",
                        &[r"\\?\D:\Games\", r"\\?\D:\Media\"],
                        Some(disk(
                            2_000_000_000_000,
                            90_000_000_000,
                            "Example SSD 2TB",
                            false,
                        )),
                        false,
                    ),
                ],
            },
            SourceDevice {
                id: 2,
                name: "nas".into(),
                owner: "alex".into(),
                state: "sending".into(),
                rate_bps: Some(84_000_000),
                last_seen_ns: now,
                last_synced_ns: now,
                volumes: vec![vol(3, "/mnt/pool", &["/mnt/pool/media"], None, false)],
            },
            SourceDevice {
                id: 3,
                name: "phone".into(),
                owner: "sam".into(),
                state: "offline".into(),
                rate_bps: None,
                last_seen_ns: None,
                last_synced_ns: None,
                volumes: vec![vol(4, "/storage/emulated/0", &[], None, true)],
            },
        ],
    }
}
