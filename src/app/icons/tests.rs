use super::*;

#[test]
fn arrow_rotate_left_matches_svg_repo_535162() {
    // FNV-1a over the RGBA pixels from the white 64px resvg 2.6.2 render
    // of https://www.svgrepo.com/show/535162/arrow-rotate-left.svg.
    let img = image::load_from_memory(Icon::ArrowRotateLeft.png()).unwrap().to_rgba8();
    let hash = img.as_raw().iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    assert_eq!(hash, 0x032bbd0628073ba8);
}

fn fnv1a_rgba(icon: Icon) -> u64 {
    let img = image::load_from_memory(icon.png()).unwrap().to_rgba8();
    img.as_raw().iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

#[test]
fn navigation_rail_masks_match_their_svg_repo_sources() {
    // FNV-1a over the RGBA pixels of the white 64px resvg renders of the
    // SVG Repo assets chosen for the navigation rail:
    assert_eq!(fnv1a_rgba(Icon::AlignTextJustify), 0x9be96fe30f390d25, "https://www.svgrepo.com/show/535128/align-text-justify.svg");
    assert_eq!(fnv1a_rgba(Icon::Video), 0x8bc696756c04cd05, "https://www.svgrepo.com/svg/535719/video");
    assert_eq!(fnv1a_rgba(Icon::VolumeHigh), 0xf5f4858da9cae65b, "https://www.svgrepo.com/show/535722/volume-high.svg");
    assert_eq!(fnv1a_rgba(Icon::Camera), 0xc2c6396999875fe5, "https://www.svgrepo.com/show/535246/camera.svg");
    assert_eq!(fnv1a_rgba(Icon::Cursor), 0xdaa555030d6384dc, "https://www.svgrepo.com/show/535338/cursor.svg");
    assert_eq!(fnv1a_rgba(Icon::Bolt), 0xe12c8629dc452205, "https://www.svgrepo.com/show/535218/bolt.svg");
    assert_eq!(fnv1a_rgba(Icon::Command), 0x0709696e5bc8f685, "https://www.svgrepo.com/svg/535321/command");
    assert_eq!(fnv1a_rgba(Icon::CommentsSlash), 0xb94cdd46c29c94d5, "https://www.svgrepo.com/svg/535322/comments-slash");
    assert_eq!(fnv1a_rgba(Icon::Indent), 0xc1d563da552a94a5, "https://www.svgrepo.com/svg/535450/indent");
}

#[test]
fn capture_icons_match_their_svg_repo_sources() {
    // FNV-1a over the RGBA pixels of the white 64px masks from:
    assert_eq!(fnv1a_rgba(Icon::VectorSquare), 0xab41b62307224b8d, "https://www.svgrepo.com/svg/535720/vector-square");
    assert_eq!(fnv1a_rgba(Icon::VideoCamera), 0xeda28e9f10a1d825, "https://www.svgrepo.com/svg/535721/video-camera");
}

#[test]
fn every_icon_decodes_to_a_64_pixel_mask() {
    for icon in [
        Icon::Ban, Icon::Bolt, Icon::Camera, Icon::CardStack, Icon::Command, Icon::CommentsSlash, Icon::CursorClick, Icon::Palette, Icon::GaugeHigh,
        Icon::Activity, Icon::AlignTextLeft, Icon::AlignTextJustify, Icon::AngleDown, Icon::AngleLeft, Icon::AngleRight,
        Icon::ArrowDownLeft, Icon::ArrowDownRight, Icon::ArrowRotateLeft, Icon::ArrowRotateRight,
        Icon::ArrowsRepeat, Icon::ArrowsRotateClockwise, Icon::ArrowULeftUp, Icon::ArrowURightUp, Icon::ArrowUpLeft, Icon::ArrowUpRight, Icon::Checkmark,
        Icon::Circle, Icon::CirclePause, Icon::CircleStop, Icon::ClosedCaptioning, Icon::Cog, Icon::Crop,
        Icon::Layers, Icon::Cursor, Icon::Desktop, Icon::EyeSlash, Icon::Flashlight, Icon::Hand, Icon::Image, Icon::Images, Icon::Indent,
        Icon::Copy, Icon::Keyboard, Icon::Mobile, Icon::Moon, Icon::Pause, Icon::Play, Icon::Robot, Icon::Scissors, Icon::Screencast,
        Icon::SkipBackward, Icon::SquarePlus, Icon::Stop, Icon::Stopwatch, Icon::Sun, Icon::Text,
        Icon::TriangleExclamation, Icon::Trash, Icon::VectorSquare, Icon::Video, Icon::VideoCamera, Icon::VolumeHigh,
        Icon::VolumeX, Icon::Waveform, Icon::Window, Icon::X, Icon::ZoomIn, Icon::ZoomOut,
    ] {
        let img = image::load_from_memory(icon.png()).unwrap_or_else(|e| panic!("{}: {e}", icon.slug()));
        assert_eq!((img.width(), img.height()), (64, 64), "{}", icon.slug());
    }
}
