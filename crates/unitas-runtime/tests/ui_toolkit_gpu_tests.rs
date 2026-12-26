use unitas_asset::ui_toolkit_import::{
    encode_cooked_style_sheet, encode_cooked_visual_tree, parse_uss, parse_uxml,
};
use unitas_render::{CaptureFrame, Renderer};
use unitas_runtime::Runtime;

const FRAME_SIZE: u32 = 256;
const PANEL_WIDTH: u32 = 200;
const PANEL_HEIGHT: u32 = 120;
const LABEL_WIDTH: u32 = 120;
const LABEL_HEIGHT: u32 = 40;
const PANEL_RED: [u8; 3] = [255, 0, 0];
const BORDER_GREEN: [u8; 3] = [0, 255, 0];
const BUTTON_BLUE: [u8; 3] = [0, 0, 255];
const TEXT_WHITE: [u8; 3] = [255, 255, 255];
const COLOUR_TOLERANCE: u8 = 12;
const TEXT_TOLERANCE: u8 = 40;

const UXML: &str = r#"<ui:UXML xmlns:ui="UnityEngine.UIElements">
    <ui:VisualElement name="root" class="root" style="flex-direction: column; align-items: flex-start; justify-content: flex-start;">
        <ui:VisualElement name="panel" class="panel" style="width: 200px; height: 120px; padding: 10px; background-color: #ff0000; flex-direction: column; align-items: flex-start; justify-content: flex-start;">
            <ui:Label name="greeting" class="greeting" text="Hello" style="width: 120px; height: 40px;" />
            <ui:Button name="confirm" class="confirm" text="OK" style="width: 120px; height: 40px;" />
        </ui:VisualElement>
    </ui:VisualElement>
</ui:UXML>"#;

const USS: &str = r"Label { color: #ffffff; font-size: 24px; }
.panel { border-width: 4px; border-color: #00ff00; }
#confirm { background-color: #0000ff; }
.confirm { color: #000000; font-size: 24px; }";

fn cooked_uxml() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let tree = parse_uxml(UXML).map_err(|error| format!("{error}"))?;
    Ok(encode_cooked_visual_tree(&tree))
}

fn cooked_uss() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let sheet = parse_uss(USS).map_err(|error| format!("{error}"))?;
    Ok(encode_cooked_style_sheet(&sheet))
}

fn gpu_available() -> bool {
    match Renderer::new() {
        Ok(renderer) => {
            drop(renderer);
            true
        }
        Err(error) => {
            eprintln!("skipping the UI Toolkit GPU capture test, no GPU device available: {error}");
            false
        }
    }
}

fn capture_ui_toolkit_frame() -> Result<(CaptureFrame, CaptureFrame), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    runtime.set_ui_screen_size(FRAME_SIZE as f32, FRAME_SIZE as f32);
    let entity = runtime.create_runtime_object("UIDocument")?;
    let baseline = runtime.capture_scene_frame(FRAME_SIZE, FRAME_SIZE)?;
    let document = runtime.ui_toolkit_document_create(entity.as_u64(), 0);
    assert_ne!(
        document, 0,
        "the runtime must hand out a UI Toolkit document id"
    );
    runtime
        .ui_toolkit_load_cooked_visual_tree(document, &cooked_uxml()?)
        .map_err(|error| format!("{error}"))?;
    runtime
        .ui_toolkit_add_cooked_style_sheet(document, &cooked_uss()?)
        .map_err(|error| format!("{error}"))?;
    let frame = runtime.capture_scene_frame(FRAME_SIZE, FRAME_SIZE)?;
    Ok((baseline, frame))
}

fn close_to(pixel: [u8; 4], colour: [u8; 3], tolerance: u8) -> bool {
    pixel[0].abs_diff(colour[0]) <= tolerance
        && pixel[1].abs_diff(colour[1]) <= tolerance
        && pixel[2].abs_diff(colour[2]) <= tolerance
}

fn count_pixels(
    frame: &CaptureFrame,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    predicate: impl Fn([u8; 4]) -> bool,
) -> usize {
    let mut count = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            if predicate(frame.image.get_pixel(x, y)) {
                count += 1;
            }
        }
    }
    count
}

fn id_at(frame: &CaptureFrame, x: u32, y: u32) -> u32 {
    frame.id_map[(y as usize) * (frame.image.width as usize) + (x as usize)]
}

fn assert_panel_background(frame: &CaptureFrame) {
    for (x, y) in [(150, 20), (170, 60), (30, 100)] {
        let pixel = frame.image.get_pixel(x, y);
        assert!(
            close_to(pixel, PANEL_RED, COLOUR_TOLERANCE),
            "the panel background must cover ({x}, {y}), found {pixel:?}"
        );
    }
}

fn assert_panel_border(frame: &CaptureFrame) {
    for (x, y) in [(2, 60), (100, 2), (197, 60), (100, 117)] {
        let pixel = frame.image.get_pixel(x, y);
        assert!(
            close_to(pixel, BORDER_GREEN, COLOUR_TOLERANCE),
            "the panel border must cover ({x}, {y}), found {pixel:?}"
        );
    }
}

fn assert_label_text(frame: &CaptureFrame) {
    let glyphs = count_pixels(frame, 12, 16, 128, 48, |pixel| {
        close_to(pixel, TEXT_WHITE, TEXT_TOLERANCE)
    });
    assert!(
        glyphs >= 8,
        "the label text must draw glyphs inside the label rect, found {glyphs} near-white pixels"
    );
}

fn assert_button_text(frame: &CaptureFrame) {
    let background = count_pixels(frame, 12, 56, 128, 88, |pixel| {
        close_to(pixel, BUTTON_BLUE, TEXT_TOLERANCE)
    });
    assert!(
        background >= 500,
        "the button background must fill its laid-out rect, found {background} blue pixels"
    );
    let glyphs = count_pixels(frame, 12, 56, 128, 88, |pixel| {
        !close_to(pixel, BUTTON_BLUE, TEXT_TOLERANCE)
    });
    assert!(
        glyphs >= 8,
        "the button text must draw glyphs over its background, found {glyphs} non-blue pixels"
    );
}

fn assert_outside_keeps_the_background(baseline: &CaptureFrame, frame: &CaptureFrame) {
    for (x, y) in [(240, 240), (220, 60), (100, 200), (5, 250)] {
        let pixel = frame.image.get_pixel(x, y);
        let clear = baseline.image.get_pixel(x, y);
        assert_eq!(
            pixel, clear,
            "the area outside the panel must keep the capture background at ({x}, {y})"
        );
        assert!(
            !close_to(pixel, PANEL_RED, COLOUR_TOLERANCE),
            "the area outside the panel must not carry the panel colour at ({x}, {y})"
        );
    }
}

#[test]
fn the_ui_toolkit_document_paints_its_panel_border_and_text_into_the_captured_frame()
-> Result<(), Box<dyn std::error::Error>> {
    if !gpu_available() {
        return Ok(());
    }
    let (baseline, frame) = capture_ui_toolkit_frame()?;
    assert_panel_background(&frame);
    assert_panel_border(&frame);
    assert_label_text(&frame);
    assert_button_text(&frame);
    assert_outside_keeps_the_background(&baseline, &frame);
    eprintln!(
        "panel centre {:?}, border {:?}, label glyphs {}, button glyphs {}, outside {:?}",
        frame.image.get_pixel(170, 60),
        frame.image.get_pixel(2, 60),
        count_pixels(&frame, 12, 16, 128, 48, |pixel| close_to(
            pixel,
            TEXT_WHITE,
            TEXT_TOLERANCE
        )),
        count_pixels(&frame, 12, 56, 128, 88, |pixel| !close_to(
            pixel,
            BUTTON_BLUE,
            TEXT_TOLERANCE
        )),
        frame.image.get_pixel(240, 240)
    );
    Ok(())
}

#[test]
fn the_capture_records_the_ui_toolkit_panel_and_text_objects()
-> Result<(), Box<dyn std::error::Error>> {
    if !gpu_available() {
        return Ok(());
    }
    let (_baseline, frame) = capture_ui_toolkit_frame()?;
    let panel = frame.objects.iter().find(|object| {
        object.bounds.x == 0
            && object.bounds.y == 0
            && object.bounds.width.abs_diff(PANEL_WIDTH) <= 2
            && object.bounds.height.abs_diff(PANEL_HEIGHT) <= 2
    });
    let panel = panel.ok_or("the capture must record the panel background object")?;
    assert_eq!(
        id_at(&frame, 150, 20),
        panel.id,
        "the panel object must own the pixels of its background"
    );
    let texts = frame
        .objects
        .iter()
        .filter(|object| {
            object.bounds.width.abs_diff(LABEL_WIDTH) <= 2
                && object.bounds.height.abs_diff(LABEL_HEIGHT) <= 2
        })
        .count();
    assert!(
        texts >= 2,
        "the capture must record the label and the button text objects, found {texts}"
    );
    Ok(())
}
