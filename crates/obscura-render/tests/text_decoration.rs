#![cfg(feature = "paint")]

use obscura_dom::parse_html;
use obscura_render::paint_dom;

fn render(markup: &str) -> tiny_skia::Pixmap {
    let tree = parse_html(&format!(
        "<style>body{{margin:8px;font:32px/48px sans-serif;color:green}}</style>{markup}"
    ));
    paint_dom(&tree, (320.0, 160.0), None).unwrap()
}

fn decorated(lines: &str) -> tiny_skia::Pixmap {
    render(&format!(
        "<span style='text-decoration:{lines}'>MMMM</span>"
    ))
}

fn changed_rows(baseline: &tiny_skia::Pixmap, actual: &tiny_skia::Pixmap) -> Vec<usize> {
    baseline
        .pixels()
        .chunks(320)
        .zip(actual.pixels().chunks(320))
        .enumerate()
        .filter_map(|(row, (before, after))| (before != after).then_some(row))
        .collect()
}

#[test]
fn all_three_text_decoration_lines_paint_in_distinct_vertical_bands() {
    let baseline = decorated("none");
    let overline = changed_rows(&baseline, &decorated("overline"));
    let strike = changed_rows(&baseline, &decorated("line-through"));
    let underline = changed_rows(&baseline, &decorated("underline"));
    assert!(!overline.is_empty(), "overline must paint");
    assert!(!strike.is_empty(), "line-through must paint");
    assert!(!underline.is_empty(), "underline must paint");
    assert!(overline.last().unwrap() < strike.first().unwrap());
    assert!(strike.last().unwrap() < underline.first().unwrap());
    let longhand = render("<span style='text-decoration-line:overline line-through'>MMMM</span>");
    assert_eq!(longhand.data(), decorated("overline line-through").data());
}

#[test]
fn combined_text_decoration_lines_preserve_each_individual_stroke() {
    let baseline = decorated("none");
    let individual = [
        decorated("underline"),
        decorated("overline"),
        decorated("line-through"),
    ];
    let combined = decorated("underline overline line-through");
    for (index, expected) in combined.pixels().iter().enumerate() {
        let painted = individual
            .iter()
            .find_map(|image| {
                (image.pixels()[index] != baseline.pixels()[index]).then_some(image.pixels()[index])
            })
            .unwrap_or(baseline.pixels()[index]);
        assert_eq!(*expected, painted, "pixel {index}");
    }
}

#[test]
fn text_decoration_propagates_through_inline_descendants_and_none_resets_own_lines() {
    let nested = render("<span style='text-decoration:line-through'><span style='text-decoration:none'>MMMM</span></span>");
    assert_eq!(nested.data(), decorated("line-through").data());
    let combined = render("<span style='text-decoration:overline'><span style='text-decoration:line-through'>MMMM</span></span>");
    assert_eq!(combined.data(), decorated("overline line-through").data());
    let reset = render(
        "<span style='text-decoration:overline line-through;text-decoration:none'>MMMM</span>",
    );
    assert_eq!(reset.data(), decorated("none").data());
}

#[test]
fn text_decoration_respects_transparency_and_wrapped_lines() {
    let transparent = render("<span style='color:transparent;text-decoration:underline overline line-through'>MMMM</span>");
    let empty = render("");
    assert_eq!(transparent.data(), empty.data());
    let plain = render("<div style='width:90px'>MMMM MMMM</div>");
    for lines in ["overline", "line-through"] {
        let wrapped = render(&format!(
            "<div style='width:90px;text-decoration:{lines}'>MMMM MMMM</div>"
        ));
        let rows = changed_rows(&plain, &wrapped);
        assert!(rows.iter().any(|row| *row < 56), "first line {lines}");
        assert!(rows.iter().any(|row| *row >= 56), "second line {lines}");
    }
}

#[test]
fn supports_accepts_the_implemented_text_decoration_lines() {
    let result = render("<span>MMMM</span><style>@supports (text-decoration-line: overline line-through) {span{text-decoration:overline line-through}}</style>");
    assert_eq!(result.data(), decorated("overline line-through").data());
}

#[test]
fn u_ins_s_strike_del_have_their_ua_text_decoration() {
    let underline = decorated("underline");
    let strike = decorated("line-through");
    for tag in ["u", "ins"] {
        assert!(render(&format!("<{tag}>MMMM</{tag}>")).data() == underline.data(), "{tag}");
    }
    for tag in ["s", "strike", "del"] {
        assert!(render(&format!("<{tag}>MMMM</{tag}>")).data() == strike.data(), "{tag}");
    }
    assert!(render("<u style='text-decoration:none'>MMMM</u>").data() == decorated("none").data());
}

/// A shared 1px collapsed border paints as one crisp line on the pixel grid, not two half lines.
#[test]
fn collapsed_table_borders_paint_one_crisp_shared_line() {
    let tree = parse_html(
        "<html><body style='margin:0;background:#fff'>\
         <table style='border-collapse:collapse;font:16px serif'><tr><td style='border:1px solid #000'>&nbsp;</td><td style='border:1px solid #000'>&nbsp;</td></tr></table></body></html>",
    );
    let pix = paint_dom(&tree, (60.0, 40.0), None).unwrap();
    let red = |x: u32, y: u32| pix.pixel(x, y).unwrap().red();
    let row: Vec<u8> = (0..16).map(|x| red(x, 10)).collect();
    assert_eq!(row, [0, 255, 255, 255, 255, 255, 255, 0, 255, 255, 255, 255, 255, 255, 0, 255]);
    assert_eq!((red(5, 0), red(5, 1)), (0, 255));
}

/// A failed `<img>` without alt takes Chrome's 16x16 broken-image box; `alt=""` takes none.
#[test]
fn failed_images_take_the_broken_image_box() {
    let first_red_row = |img: &str| {
        let tree = parse_html(&format!(
            "<html><body style='margin:0;background:#fff'><div>{img}</div><div style='background:red;height:4px'></div></body></html>"
        ));
        let pix = paint_dom(&tree, (60.0, 60.0), None).unwrap();
        (0..60).find(|&y| { let p = pix.pixel(30, y).unwrap(); p.red() == 255 && p.green() == 0 })
    };
    assert_eq!(first_red_row("<img src='http://127.0.0.1:1/x.png'>"), Some(16));
    assert_eq!(first_red_row("<img src='http://127.0.0.1:1/x.png' alt=''>"), Some(0));
}

/// Failed images paint like Chrome: a silver 1px frame with the broken-image icon at (2,2) when
/// sized, the bare icon when not.
#[test]
fn failed_images_paint_chrome_broken_image_icon() {
    let paint = |img: &str| {
        let tree = parse_html(&format!("<html><body style='margin:0;background:#fff'>{img}</body></html>"));
        paint_dom(&tree, (80.0, 60.0), None).unwrap()
    };
    let rgb = |pix: &tiny_skia::Pixmap, x: u32, y: u32| {
        let p = pix.pixel(x, y).unwrap();
        (p.red(), p.green(), p.blue())
    };
    let sized = paint("<img src='http://127.0.0.1:1/x.png' width=60 height=40>");
    assert_eq!(rgb(&sized, 0, 0), (192, 192, 192));
    assert_eq!(rgb(&sized, 59, 39), (192, 192, 192));
    assert_eq!(rgb(&sized, 30, 30), (255, 255, 255));
    assert_eq!(rgb(&sized, 61, 10), (255, 255, 255));
    assert_ne!(rgb(&sized, 3, 3), (255, 255, 255), "icon inside the frame");
    let bare = paint("<img src='http://127.0.0.1:1/x.png'>");
    assert_ne!(rgb(&bare, 1, 1), (255, 255, 255), "icon at the origin");
    assert_eq!(rgb(&bare, 20, 5), (255, 255, 255));
}

/// `background-clip: text` paints through descendants' transparent text too, also when the line
/// holds images (the office.com hero: "<i>Work smarter</i> across <span>Microsoft 365</span> <img>").
#[test]
fn clip_text_background_paints_descendant_text() {
    let painted = |html: &str| {
        let tree = parse_html(&format!("<html><body style='margin:0;background:#fff'>{html}</body></html>"));
        let pix = paint_dom(&tree, (320.0, 80.0), None).unwrap();
        pix.pixels().iter().filter(|p| p.red() < 128 && p.green() < 128 && p.blue() < 128).count()
    };
    let style = "font:32px serif;background:linear-gradient(#000,#000);-webkit-background-clip:text;background-clip:text;-webkit-text-fill-color:transparent;color:transparent";
    let nested = painted(&format!("<h1 style='margin:0;{style}'><i>MMMM</i><img src='x' width=1 height=1></h1>"));
    let direct = painted(&format!("<h1 style='margin:0;{style}'>MMMM<img src='x' width=1 height=1></h1>"));
    assert!(direct > 100, "direct text paints ({direct})");
    assert!(nested > direct / 2, "descendant text paints too ({nested} vs {direct})");
}

/// An absolutely positioned pseudo honours its own opacity: Material's state layer (`::before`
/// filled with the button color at opacity 0) must not paint a solid block over the button.
#[test]
fn transparent_pseudo_state_layer_does_not_paint() {
    let blue = |opacity: &str| {
        let css = format!("button{{position:relative;color:#0b57d0;background:none;border:0;font:16px serif}}\
            .a button:not(.b)::before{{background-color:#0b57d0;content:\"\";opacity:{opacity};position:absolute;inset:-1px -5px;z-index:-1}}");
        let tree = parse_html(&format!("<html><head><style>{css}</style></head><body style='margin:0;background:#fff'><div class=a><button>Forgot email?</button></div></body></html>"));
        let pix = paint_dom(&tree, (200.0, 40.0), None).unwrap();
        pix.pixels().iter().filter(|p| p.blue() > 150 && p.red() < 60).count()
    };
    assert!(blue("0") < 400, "only the text is blue ({})", blue("0"));
    assert!(blue("1") > 1500, "an opaque layer still paints ({})", blue("1"));
}

/// Every animation in an element's list runs: the second one (a slide-up after a fade) lands too.
#[test]
fn second_css_animation_in_the_list_is_applied() {
    let tree = parse_html(
        "<html><head><style>@keyframes fade{from{opacity:0}to{opacity:1}} @keyframes slide{from{transform:translateY(40px)}to{transform:translateY(0)}}\
         .t{position:absolute;top:0;left:0;width:20px;height:20px;background:#f00;transform:translateY(40px);animation:fade .2s linear .2s both,slide .4s ease .2s both}</style></head>\
         <body style='margin:0;background:#fff'><div class=t></div></body></html>",
    );
    let pix = obscura_render::paint_dom_scrolled_at_animation_time(
        &tree, (60.0, 80.0), None, (0.0, 0.0), obscura_render::AnimationSampleTime { milliseconds: 2000.0 },
    ).unwrap();
    let red = |y: u32| { let p = pix.pixel(10, y).unwrap(); p.red() > 200 && p.green() < 60 };
    assert!(red(5), "slid back to the top");
    assert!(!red(50), "not left at translateY(40px)");
}

/// Positioned boxes with `z-index: auto` share the z-index-0 band with fixed boxes and paint in
/// tree order, so a relative card paints over an earlier fixed full-page background (Microsoft's
/// sign-in card).
#[test]
fn relative_box_paints_over_an_earlier_fixed_background() {
    let pixmap = render(
        "<div style='position:fixed;top:0;left:0;right:0;bottom:0;background:#f00'></div>\
         <div style='position:absolute;width:100%;height:100%'>\
         <div style='position:relative;width:100px;height:100px;margin:50px;background:#fff'>\
         <div style='position:absolute;z-index:-1;inset:0;background:#fff;opacity:0'></div></div></div>",
    );
    let inside = pixmap.pixel(80, 80).unwrap();
    let outside = pixmap.pixel(300, 150).unwrap();
    assert_eq!((inside.red(), inside.green(), inside.blue()), (255, 255, 255));
    assert_eq!((outside.red(), outside.green(), outside.blue()), (255, 0, 0));
}
