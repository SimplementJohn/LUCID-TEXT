//! Whole documents, from their XML to the view.

// Not the one of GPUI.
use core::prelude::v1::test;
use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;

use super::flow::lay;
use super::model::{Block, Document, Paragraph, numbers, numeral};
use super::page::{Item, Page, Pages};
use super::view::{DocxEvent, DocxView};
use super::zip::Zip;
use super::zip::tests::{compound, pack};
use super::{is_docx, read};
use crate::contents::LightEvent;

const NAMES: &str = concat!(
    "xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main' ",
    "xmlns:r='http://schemas.openxmlformats.org/officeDocument/2006/relationships' ",
    "xmlns:wp='http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing' ",
    "xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main' ",
    "xmlns:pic='http://schemas.openxmlformats.org/drawingml/2006/picture'"
);
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// A small page: 400 × 300 pixels, 20 around it.
const PAGE: &str = "<w:pgSz w:w='6000' w:h='4500'/><w:pgMar w:top='300' w:right='300' w:bottom='300' w:left='300' \
                    w:header='100' w:footer='100'/>";

fn text(text: &str) -> String {
    format!("<w:r><w:t xml:space='preserve'>{text}</w:t></w:r>")
}

fn paragraph(format: &str, inside: &str) -> String {
    format!("<w:p><w:pPr>{format}</w:pPr>{inside}</w:p>")
}

fn plain(letters: &str) -> String {
    paragraph("", &text(letters))
}

/// `parts`: more of them, each without its outermost names.
fn file(body: &str, section: &str, parts: &[(&str, &str)]) -> Vec<u8> {
    let document =
        format!("<w:document {NAMES}><w:body>{body}<w:sectPr>{PAGE}{section}</w:sectPr></w:body></w:document>");
    let mut all = vec![("word/document.xml".to_owned(), document)];
    for (name, inside) in parts {
        let (tag, rest) = inside.split_once('>').unwrap();
        all.push((format!("word/{name}"), format!("{tag} {NAMES}>{rest}")));
    }
    let all: Vec<(&str, &[u8])> = all.iter().map(|(name, part)| (&**name, part.as_bytes())).collect();
    pack(&all)
}

fn document(bytes: Vec<u8>) -> Document {
    read::read(&Zip::open(Arc::new(bytes)).unwrap()).unwrap()
}

fn laid(bytes: Vec<u8>, cx: &TestAppContext) -> (Document, Pages) {
    let document = document(bytes);
    let pages = lay(&document, cx.text_system().clone(), None);
    (document, pages)
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks
        .filter_map(|block| match block {
            Block::Paragraph(paragraph) => Some(paragraph),
            Block::Table(_) => None,
        })
        .collect()
}

fn words(items: &[Item]) -> String {
    let texts = items.iter().filter_map(|item| match item {
        Item::Text(text) if !text.is_filling => Some(text.text.to_string()),
        _ => None,
    });
    texts.collect::<Vec<_>>().join("|")
}

fn all_words(page: &Page) -> String {
    words(&[&page.behind[..], &page.items, &page.front].concat())
}

#[test]
fn numbers_are_written_as_word_does() {
    let written = |name: &str, count| numeral(count, numbers(name));
    assert_eq!(written("lowerRoman", 1994), "mcmxciv");
    assert_eq!(written("upperLetter", 28), "BB");
    assert_eq!(written("decimalZero", 7), "07");
    assert_eq!(written("ordinal", 12), "12th");
    assert_eq!(written("bullet", 3), "");
}

#[test]
fn styles_are_inherited_and_changed() {
    let styles = "<w:styles><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii='Arial'/><w:sz w:val='24'/></w:rPr>\
        </w:rPrDefault></w:docDefaults>\
        <w:style w:type='paragraph' w:styleId='A'><w:name w:val='a'/><w:pPr><w:spacing w:before='150'/><w:jc w:val='center'/></w:pPr>\
        <w:rPr><w:b/></w:rPr></w:style>\
        <w:style w:type='paragraph' w:styleId='B'><w:name w:val='heading 2'/><w:basedOn w:val='A'/><w:rPr><w:i/><w:color w:val='336699'/></w:rPr></w:style>\
        <w:style w:type='paragraph' w:styleId='X'><w:basedOn w:val='Y'/></w:style>\
        <w:style w:type='paragraph' w:styleId='Y'><w:basedOn w:val='X'/></w:style></w:styles>";
    let body = paragraph(
        "<w:pStyle w:val='B'/>",
        "<w:r><w:rPr><w:b w:val='0'/></w:rPr><w:t>one</w:t></w:r><w:r><w:t>two</w:t></w:r>",
    ) + &paragraph("<w:pStyle w:val='X'/>", &text("a ring of styles"));
    let document = document(file(&body, "", &[("styles.xml", styles)]));
    let first = paragraphs(&document)[0];
    assert_eq!(first.format.before, 10.);
    assert_eq!(first.format.align, super::model::Align::Center);
    let looks: Vec<_> = first
        .inlines
        .iter()
        .filter_map(|inline| match inline {
            super::model::Inline::Text { look, .. } => Some(&document.looks[*look as usize]),
            _ => None,
        })
        .collect();
    assert_eq!((looks[0].bold, looks[1].bold, looks[0].italic), (false, true, true));
    assert_eq!(
        (looks[0].size, looks[0].colour, &*looks[0].font),
        (24, Some(0x3366_99ff), "Arial")
    );
    // "heading 2" has a level by its name alone.
    assert_eq!(document.headings.len(), 1);
    assert_eq!(document.headings[0].title, "onetwo");
}

#[test]
fn lists_count_and_begin_again() {
    let level = |level: usize, format: &str, text: &str| {
        format!(
            "<w:lvl w:ilvl='{level}'><w:start w:val='1'/><w:numFmt w:val='{format}'/><w:lvlText w:val='{text}'/></w:lvl>"
        )
    };
    let numbering = format!(
        "<w:numbering><w:abstractNum w:abstractNumId='0'>{}{}</w:abstractNum>\
         <w:abstractNum w:abstractNumId='1'><w:lvl w:ilvl='0'><w:numFmt w:val='bullet'/><w:lvlText w:val='&#xF0B7;'/>\
         <w:rPr><w:rFonts w:ascii='Symbol' w:hAnsi='Symbol'/></w:rPr></w:lvl></w:abstractNum>\
         <w:num w:numId='1'><w:abstractNumId w:val='0'/></w:num><w:num w:numId='2'><w:abstractNumId w:val='1'/></w:num>\
         <w:num w:numId='3'><w:abstractNumId w:val='0'/><w:lvlOverride w:ilvl='0'><w:startOverride w:val='5'/></w:lvlOverride></w:num>\
         </w:numbering>",
        level(0, "decimal", "%1."),
        level(1, "lowerLetter", "%1.%2)")
    );
    let item = |list: usize, level: usize| {
        let format = format!("<w:numPr><w:ilvl w:val='{level}'/><w:numId w:val='{list}'/></w:numPr>");
        paragraph(&format, &text("x"))
    };
    let body: String = [(1, 0), (1, 1), (1, 1), (1, 0), (1, 1), (2, 0), (3, 0)]
        .map(|(list, level)| item(list, level))
        .concat();
    let document = document(file(&body, "", &[("numbering.xml", &numbering)]));
    let markers: Vec<_> = paragraphs(&document)
        .iter()
        .map(|paragraph| paragraph.marker.as_ref().unwrap().text.to_string())
        .collect();
    assert_eq!(markers, ["1.", "1.a)", "1.b)", "2.", "2.a)", "•", "5."]);
}

#[test]
fn changes_that_were_deleted_are_gone() {
    let body = paragraph(
        "",
        &format!(
            "<w:ins w:id='1'>{}</w:ins><w:del w:id='2'><w:r><w:delText>gone</w:delText></w:r></w:del><w:sdt><w:sdtContent>{}\
             </w:sdtContent></w:sdt><w:commentRangeStart w:id='0'/><w:r><w:commentReference w:id='0'/></w:r>",
            text("new "),
            text("held")
        ),
    );
    assert_eq!(paragraphs(&document(file(&body, "", &[])))[0].text, "new held");
}

#[gpui_kit::test]
fn text_goes_over_pages_and_headers_count_them(cx: &mut TestAppContext) {
    let field = |code: &str| format!("<w:fldSimple w:instr=' {code} '><w:r><w:t>?</w:t></w:r></w:fldSimple>");
    let header = format!(
        "<w:hdr>{}</w:hdr>",
        paragraph("", &(field("PAGE") + &text(" of ") + &field("NUMPAGES")))
    );
    let relations =
        format!("<Relationships><Relationship Id='h' Type='{RELATIONS}/header' Target='header1.xml'/></Relationships>");
    let body: String = (0..60).map(|index| plain(&format!("line {index}"))).collect();
    let bytes = file(
        &body,
        "<w:headerReference w:type='default' r:id='h'/><w:pgNumType w:start='7'/>",
        &[("header1.xml", &header), ("_rels/document.xml.rels", &relations)],
    );
    let (_, pages) = laid(bytes, cx);
    let count = pages.pages.len();
    assert!(count > 3 && pages.is_whole, "{count}");
    let first = words(&pages.pages[1].behind).replace('|', "");
    assert_eq!(first, format!("8 of {count}"));
    let all: Vec<String> = pages.pages.iter().map(|page| words(&page.items)).collect();
    let wanted: Vec<String> = (0..60).map(|index| format!("line {index}")).collect();
    assert_eq!(all.join("|"), wanted.join("|"));
    for page in &pages.pages {
        for item in &page.items {
            let Item::Text(text) = item else { continue };
            assert!(text.top >= 19. && text.bottom <= 281., "{text:?}");
        }
    }
}

#[gpui_kit::test]
fn breaks_and_kept_paragraphs_begin_pages(cx: &mut TestAppContext) {
    let body = plain("one")
        + &paragraph("", &(text("two") + "<w:r><w:br w:type='page'/></w:r>" + &text("three")))
        + &paragraph("<w:pageBreakBefore/>", &text("four"));
    let (_, pages) = laid(file(&body, "", &[]), cx);
    let all: Vec<String> = pages.pages.iter().map(|page| words(&page.items)).collect();
    assert_eq!(all, ["one|two", "three", "four"]);

    // As many lines as leave room for one more: the heading goes with its text.
    let lines = |count: usize| -> String { (0..count).map(|_| plain("x")).collect() };
    let one_page = (1..60).find(|count| laid(file(&lines(*count), "", &[]), cx).1.pages.len() > 1);
    let count = one_page.unwrap() - 2;
    let body = lines(count) + &paragraph("<w:keepNext/>", &text("title")) + &plain("text");
    let (_, pages) = laid(file(&body, "", &[]), cx);
    assert_eq!(words(&pages.pages[1].items), "title|text");
}

#[gpui_kit::test]
fn sections_have_their_own_pages_and_columns(cx: &mut TestAppContext) {
    let wide = "<w:pgSz w:w='9000' w:h='4500' w:orient='landscape'/><w:pgMar w:top='300' w:right='300' w:bottom='300' w:left='300'/>";
    let body = plain("first")
        + &paragraph(&format!("<w:sectPr>{wide}</w:sectPr>"), "")
        + &plain("a")
        + &paragraph("", "<w:r><w:br w:type='column'/></w:r>")
        + &plain("b");
    let (_, pages) = laid(file(&body, "<w:cols w:num='2' w:space='300'/>", &[]), cx);
    let sizes: Vec<_> = pages.pages.iter().map(|page| (page.width, page.height)).collect();
    assert_eq!(sizes, [(600., 300.), (400., 300.)]);
    let x: Vec<f32> = pages.pages[1]
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text(text) => Some(text.x),
            _ => None,
        })
        .collect();
    assert_eq!(x, [20., 210.]);
}

#[gpui_kit::test]
fn tables_repeat_their_head_and_keep_their_cells(cx: &mut TestAppContext) {
    let cell = |format: &str, inside: &str| format!("<w:tc><w:tcPr>{format}</w:tcPr>{inside}</w:tc>");
    let mut rows = format!(
        "<w:tr><w:trPr><w:tblHeader/></w:trPr>{}</w:tr>",
        cell("<w:gridSpan w:val='2'/>", &plain("head"))
    );
    for row in 0..40 {
        let merge = if row == 0 {
            "<w:vMerge w:val='restart'/>"
        } else {
            "<w:vMerge/>"
        };
        let first = if row == 0 { plain("tall") } else { plain("") };
        _ = write!(
            rows,
            "<w:tr>{}{}</w:tr>",
            cell(merge, &first),
            cell("", &plain(&format!("r{row}")))
        );
    }
    let body = format!(
        "<w:tbl><w:tblPr><w:tblW w:w='3000' w:type='dxa'/><w:tblBorders><w:insideV w:val='single' w:sz='8' w:color='FF0000'/>\
         </w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w='1000'/><w:gridCol w:w='2000'/></w:tblGrid>{rows}</w:tbl>"
    );
    let (_, pages) = laid(file(&body, "", &[]), cx);
    assert!(pages.pages.len() > 1);
    let all: Vec<String> = pages.pages.iter().map(|page| words(&page.items)).collect();
    for page in &all {
        assert!(page.starts_with("head|"), "{page}");
    }
    let mut rest = all.join("|").replace("head|", "");
    rest = rest.replace("tall|", "").replace("|tall", "");
    let wanted: Vec<String> = (0..40).map(|row| format!("r{row}")).collect();
    assert_eq!(rest, wanted.join("|"));
    let is_red = |item: &Item| {
        matches!(
            item,
            Item::Rule {
                colour: Some(0xff00_00ff),
                ..
            }
        )
    };
    assert!(pages.pages.iter().all(|page| page.items.iter().any(is_red)));
}

#[gpui_kit::test]
fn a_tab_leads_to_the_end_with_its_dots(cx: &mut TestAppContext) {
    let format = "<w:tabs><w:tab w:val='right' w:leader='dot' w:pos='5400'/></w:tabs>";
    let body = paragraph(format, &(text("Title") + "<w:r><w:tab/></w:r>" + &text("12")));
    let (_, pages) = laid(file(&body, "", &[]), cx);
    let texts: Vec<_> = pages.pages[0]
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text(text) => Some(text),
            _ => None,
        })
        .collect();
    assert!(texts[1].is_filling && texts[1].text.starts_with("..."));
    assert!((texts[2].x + texts[2].width - 380.).abs() < 0.1, "{:?}", texts[2]);
}

#[gpui_kit::test]
fn notes_stand_at_the_foot_of_their_page(cx: &mut TestAppContext) {
    let notes = format!(
        "<w:footnotes><w:footnote w:id='2'>{}</w:footnote></w:footnotes>",
        plain("the note")
    );
    let body = paragraph("", &(text("word") + "<w:r><w:footnoteReference w:id='2'/></w:r>")) + &plain("next");
    let (document, pages) = laid(file(&body, "", &[("footnotes.xml", &notes)]), cx);
    assert_eq!(document.notes.len(), 1);
    let last = pages.pages[0].items.iter().rev().find_map(|item| match item {
        Item::Text(text) => Some((text.text.to_string(), text.bottom)),
        _ => None,
    });
    let (text, bottom) = last.unwrap();
    assert_eq!(text, "the note");
    assert!((bottom - 280.).abs() < 1., "{bottom}");
    assert!(pages.marks.contains_key("note 0"));
}

/// Files that somebody made to do harm, or that are only broken.
#[gpui_kit::test]
fn odd_documents_do_no_harm(cx: &mut TestAppContext) {
    let deep = |tag: &str, count: usize| {
        format!(
            "{}{}{}",
            format!("<w:{tag}>").repeat(count),
            plain("x"),
            format!("</w:{tag}>").repeat(count)
        )
    };
    let mut tables = plain("x");
    for _ in 0..90 {
        tables = format!(
            "<w:tbl><w:tr><w:tc>{tables}{tables_end}</w:tc></w:tr></w:tbl>",
            tables_end = plain("")
        );
    }
    let huge = "<w:tbl><w:tblPr><w:tblW w:w='99999999' w:type='dxa'/></w:tblPr><w:tblGrid><w:gridCol w:w='-5'/></w:tblGrid><w:tr>\
                <w:tc><w:tcPr><w:gridSpan w:val='2000000000'/><w:tcMar><w:left w:w='90000000'/></w:tcMar></w:tcPr><w:p/></w:tc></w:tr></w:tbl>";
    let small = "<w:pgSz w:w='1' w:h='1'/><w:pgMar w:top='90000' w:bottom='90000' w:left='-90000' w:right='900000'/>\
                 <w:cols w:num='900000' w:space='90000'/>";
    let cases = [
        file(&deep("sdtContent", 400), "", &[]),
        file(&tables, "", &[]),
        file(huge, "", &[]),
        file(&plain(&"x".repeat(20_000)), small, &[]),
        file(
            &paragraph(
                "<w:ind w:left='999999' w:hanging='-999999'/><w:spacing w:line='1' w:lineRule='exact'/>",
                &text("a b c"),
            ),
            "",
            &[],
        ),
        file(
            &paragraph("<w:spacing w:before='-2000000' w:after='90000000'/>", &text("a")).repeat(3),
            "",
            &[],
        ),
        file("", "", &[]),
    ];
    for (index, bytes) in cases.into_iter().enumerate() {
        let (_, pages) = laid(bytes, cx);
        assert!(!pages.pages.is_empty() && pages.pages.len() < 20_000, "{index}");
        for page in &pages.pages {
            assert!(page.width >= 48. && page.width.is_finite(), "{index}");
        }
    }
    // One row that is higher than a page goes on.
    let tall = format!("<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>", plain("x").repeat(100));
    let (_, pages) = laid(file(&tall, "", &[]), cx);
    let found: usize = pages
        .pages
        .iter()
        .map(|page| all_words(page).matches('x').count())
        .sum();
    assert_eq!(found, 100);
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

fn long() -> Vec<u8> {
    let body: String = (0..30)
        .map(|index| {
            let heading = paragraph(
                "<w:outlineLvl w:val='0'/><w:pageBreakBefore/>",
                &text(&format!("Part {index}")),
            );
            heading + &plain("some words")
        })
        .collect();
    let link = "<w:hyperlink r:id='l'><w:r><w:t>far</w:t></w:r></w:hyperlink>";
    let inner = "<w:hyperlink w:anchor='there'><w:r><w:t>near</w:t></w:r></w:hyperlink>";
    let last = paragraph(
        "",
        &format!("<w:bookmarkStart w:id='1' w:name='there'/>{}", text("end")),
    );
    let relations = format!(
        "<Relationships><Relationship Id='l' Type='{RELATIONS}/hyperlink' Target='https://example.org/a' TargetMode='External'/></Relationships>"
    );
    file(
        &(paragraph("", link) + &paragraph("", inner) + &body + &last),
        "",
        &[("_rels/document.xml.rels", &relations)],
    )
}

fn place_of(view: &Entity<DocxView>, word: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
    view.read_with(cx, |view, _| view.place_of(word)).unwrap()
}

#[gpui_kit::test]
fn the_view_goes_where_headings_and_links_lead(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| DocxView::new(cx));
    let (opened, light) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
    cx.update(|_, cx| {
        let (opened, light) = (opened.clone(), light.clone());
        cx.subscribe(&view, move |_, event: &DocxEvent, _| {
            opened.borrow_mut().push(event.clone())
        })
        .detach();
        cx.subscribe(&view, move |_, event: &LightEvent, _| light.borrow_mut().push(event.0))
            .detach();
    });
    view.update(cx, |view, cx| view.set_bytes(Arc::new(long()), None, cx));
    settle(cx);
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    let page = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.page_shown());
    assert_eq!(view.read_with(cx, |view, _| view.count()), 31);
    let click = |word: &str, cx: &mut VisualTestContext| {
        let at = place_of(&view, word, cx);
        cx.simulate_click(at, Modifiers::none());
        settle(cx);
    };
    click("far", cx);
    assert_eq!(*opened.borrow(), [DocxEvent::Open("https://example.org/a".into())]);
    click("near", cx);
    assert_eq!(page(cx), 30);
    cx.simulate_keystrokes("home");
    settle(cx);
    assert_eq!(page(cx), 0);
    cx.simulate_keystrokes("end");
    settle(cx);
    assert_eq!(page(cx), 30);
    if cx.debug_bounds("heading-3").is_none() {
        let button = cx.debug_bounds("show-contents").unwrap();
        cx.simulate_click(button.center(), Modifiers::none());
        settle(cx);
    }
    cx.simulate_keystrokes("home");
    settle(cx);
    let row = cx.debug_bounds("heading-3").unwrap();
    cx.simulate_click(row.center(), Modifiers::none());
    settle(cx);
    assert_eq!(page(cx), 4);
    assert_eq!(view.read_with(cx, |view, _| view.current()), Some(3));
    let moon = cx.debug_bounds("moon").unwrap();
    cx.simulate_click(moon.center(), Modifiers::none());
    assert_eq!(*light.borrow(), [true]);
}

#[gpui_kit::test]
fn letters_are_selected_and_copied(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| DocxView::new(cx));
    let row = "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>c1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>c2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let bytes = file(&(plain("first line") + &plain("second") + row), "", &[]);
    view.update(cx, |view, cx| view.set_bytes(Arc::new(bytes), None, cx));
    settle(cx);
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    let copied = |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied(cx).as_deref(), Some("first line\nsecond\nc1\tc2"));
    let (from, to) = (place_of(&view, "first line", cx), place_of(&view, "second", cx));
    cx.simulate_mouse_down(from - point(px(200.), px(0.)), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to + point(px(200.), px(0.)), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to + point(px(200.), px(0.)), MouseButton::Left, Modifiers::none());
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(copied(cx).as_deref(), Some("first line\nsecond"));
}

#[gpui_kit::test]
fn old_and_locked_documents_say_so(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| DocxView::new(cx));
    for (bytes, word) in [
        (compound("WordDocument"), "Old"),
        (compound("EncryptedPackage"), "Locked"),
        (pack(&[("word/document.xml", b"<w:document")]), "Unreadable"),
    ] {
        assert!(is_docx(&bytes));
        view.update(cx, |view, cx| view.set_bytes(Arc::new(bytes), None, cx));
        settle(cx);
        assert_eq!(view.read_with(cx, |view, _| view.trouble_name()), word);
    }
    assert!(!is_docx(b"PK\x03\x04 nothing") && !is_docx(&pack(&[("xl/workbook.xml", b"<a/>")])));
}
