//! Every colour of the program. Views name what they draw, never a colour.

use gpui_kit::{Rgba, rgb, rgba};
use win::i18n::tr;

macro_rules! colours {
    ($($(#[$doc:meta])* $name:ident = $value:expr;)*) => {
        $($(#[$doc])* pub fn $name() -> Rgba { $value })*
    };
}

colours! {
    /// Behind the text.
    ground = rgb(0x303841);
    text = rgb(0xd8dee9);
    /// Line numbers.
    faint_text = rgb(0x848b95);
    /// The number of the line with the caret.
    active_number = rgb(0xd8dee9);
    active_line = rgb(0x3a434d);
    /// The gutter beside the line with the caret.
    active_gutter = rgb(0x46525e);
    selection = rgb(0x4c5863);
    caret = rgb(0xf9ae58);
    accent = rgb(0xf9ae58);
    found = rgba(0xf9ae5840);
    found_current = rgba(0xf9ae5890);
    bracket = rgba(0xf9ae5880);
    scroll_thumb = rgba(0xa7adba70);
    scroll_thumb_active = rgba(0xa7adbab0);

    /// The bar of the tabs.
    tab_bar = rgb(0x4f565e);
    /// The active tab continues the text below it.
    tab_active = rgb(0x303841);
    tab_hover = rgb(0x5a626b);
    tab_text = rgb(0xb8bec7);
    tab_text_active = rgb(0xffffff);

    menu_bar = rgb(0x2b2b2b);
    menu = rgb(0x2b2b2b);
    menu_text = rgb(0xffffff);
    menu_faint = rgb(0x9a9a9a);
    menu_hover = rgb(0x414141);
    border = rgb(0x454545);

    status = rgb(0x2f343b);
    status_text = rgb(0xc5cad1);

    /// Of a dialog or the search bar.
    panel = rgb(0x3b444e);
    field = rgb(0x262d34);
    button = rgb(0x4f5b67);
    button_hover = rgb(0x5d6b79);
    danger = rgb(0xec5f66);
    success = rgb(0x99c794);
    /// The strip that tells about a new version.
    strip = rgb(0x3b444e);
    strip_button = rgb(0xf9ae58);
    strip_button_hover = rgb(0xfbc078);
    strip_button_text = rgb(0x22282e);
    /// Where the preview would go.
    landing = rgba(0xf9ae5830);
    /// Over the window, behind a dialog.
    veil = rgba(0x00000080);

    /// Behind a diagram, whose own colours are made for it.
    paper = rgb(0xffffff);
    /// Selected letters on it.
    paper_selection = rgb(0xb4d2f0);
    /// A page of a document in the colours of the program, a little lighter than the ground.
    sheet = rgb(0x3a434d);
    sheet_selection = rgb(0x5a6a7a);
    /// Behind a dark picture, on the dark ground.
    picture_paper = rgb(0xd8dee9);
    /// White paper and black ink in the dark colours of the program. The pages of a PDF have all between them.
    night_paper = rgb(0x363f49);
    night_ink = rgb(0xf0f3f7);
    /// Over the text of a page that is chosen, whatever its colours are.
    page_selection = rgba(0x6699cc70);
    /// The squares behind what is clear in a picture: light, in the hue of the ground.
    clear_light = rgb(0xc3cbd6);
    clear_dark = rgb(0xaab4c1);

    // The setup, light as the other ones of Windows.
    setup_page = rgb(0xffffff);
    setup_text = rgb(0x22282e);
    setup_faint = rgb(0x7a838d);
    setup_foot = rgb(0xf3f4f6);
    setup_line = rgb(0xdce0e5);
    setup_accent = rgb(0xb85c00);
    setup_accent_hover = rgb(0xa04f00);

    // The colours of code.
    code_comment = rgb(0xa6acb9);
    code_string = rgb(0x99c794);
    code_number = rgb(0xf9ae58);
    code_keyword = rgb(0xc695c6);
    code_function = rgb(0x5fb4b4);
    code_type = rgb(0xfac761);
    code_operator = rgb(0xf97b58);
    code_tag = rgb(0xec5f66);
    code_link = rgb(0x6699cc);
    code_ground = rgb(0x272e35);

    // The preview of a Markdown text.
    /// Borders of tables, rules, the bar of a quote.
    preview_line = rgb(0x4d5965);
    preview_table_head = rgb(0x3a444f);
    preview_quote = rgb(0xb2b9c4);
    /// Every second row of a table.
    stripe = rgba(0xffffff08);
}

/// Of the text in a column of a table. Neighbours are far apart.
pub fn column(index: usize) -> Rgba {
    const COLOURS: [u32; 8] = [
        0xfac761, 0x6fc3c3, 0xd3a6d3, 0x99c794, 0x7fb2e5, 0xf9a07f, 0xc9d1dc, 0xf08a90,
    ];
    rgb(COLOURS[index % COLOURS.len()])
}

/// The name of the one theme there is, for the about box.
pub fn name() -> &'static str {
    tr("Ardoise", "Slate")
}
