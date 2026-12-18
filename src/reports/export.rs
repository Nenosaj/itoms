use super::{
    Error, Result,
    model::{Report, Row, label},
};
use krilla::{
    Data, Document,
    geom::Point,
    page::PageSettings,
    text::{Font, TextDirection},
};
use serde::Deserialize;
use std::{
    fmt::Write as _,
    io::{Cursor, Write as _},
    sync::OnceLock,
};
use zip::{ZipWriter, write::SimpleFileOptions};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Format {
    Pdf,
    Docx,
    Xlsx,
    Csv,
}
impl Format {
    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Csv => "csv",
        }
    }
    pub(super) fn content_type(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Csv => "text/csv; charset=utf-8",
        }
    }
}

pub(super) fn render(format: Format, report: &Report) -> Result<Vec<u8>> {
    match format {
        Format::Csv => Ok(csv(report)),
        Format::Xlsx => xlsx(report),
        Format::Docx => docx(report),
        Format::Pdf => pdf(report),
    }
}

const HEADERS: &[&str] = &[
    "Dataset",
    "Record type",
    "Reference",
    "Title",
    "Current status",
    "Priority or risk",
    "Category",
    "Project ID",
    "Parent task ID",
    "Schedule ID",
    "Original scheduled date",
    "Deadline",
    "Review date",
    "Blocked",
    "Overdue",
    "Recorded actor",
    "Recorded action",
    "Recorded at (Manila)",
    "Related records",
];

fn details(record: &Row) -> Vec<String> {
    vec![
        label(&record.source),
        label(&record.kind),
        record.reference.clone(),
        record.title.clone(),
        label(&record.status),
        record.priority.as_deref().map(label).unwrap_or_default(),
        record.category.clone().unwrap_or_default(),
        record
            .project_id
            .map(|id| id.to_string())
            .unwrap_or_default(),
        record
            .parent_id
            .map(|id| id.to_string())
            .unwrap_or_default(),
        record
            .schedule_id
            .map(|id| id.to_string())
            .unwrap_or_default(),
        record.scheduled_day.clone().unwrap_or_default(),
        record.deadline.clone().unwrap_or_default(),
        record.review_day.clone().unwrap_or_default(),
        if record.blocked {
            "Yes".into()
        } else {
            String::new()
        },
        if record.overdue {
            "Yes".into()
        } else {
            String::new()
        },
        record.actor.clone().unwrap_or_else(|| {
            if record.source == "history" || record.at.is_some() {
                "Unavailable".into()
            } else {
                String::new()
            }
        }),
        record.action.as_deref().map(label).unwrap_or_default(),
        record.at_manila.clone().unwrap_or_default(),
        record
            .links
            .iter()
            .map(|l| format!("{} {}", label(&l.kind), l.id))
            .collect::<Vec<_>>()
            .join(", "),
    ]
}

fn detail_limit(report: &Report) -> String {
    format!(
        "{} of {} detail rows included. Summary counts cover all matching records.",
        report.items.len(),
        report.total
    )
}

fn summary_rows(report: &Report) -> Vec<[String; 3]> {
    let mut rows = vec![[
        "Report".into(),
        "Title".into(),
        format!("ITOMS Report - {}", report.title),
    ]];
    rows.extend(
        report
            .metadata
            .iter()
            .map(|(k, v)| ["Report".into(), k.clone(), v.clone()]),
    );
    rows.push([
        "Report".into(),
        "Detail coverage".into(),
        detail_limit(report),
    ]);
    rows.extend(
        report
            .metrics
            .iter()
            .map(|m| [m.group.clone(), m.label.clone(), m.value.clone()]),
    );
    for (name, entries) in [
        ("Current status distribution", &report.status_distribution),
        (
            "Current priority, severity or risk distribution",
            &report.priority_distribution,
        ),
    ] {
        rows.extend(entries.iter().map(|e| {
            [
                name.into(),
                format!("{} / {}", label(&e.kind), label(&e.value)),
                e.total.to_string(),
            ]
        }));
    }
    for t in &report.trend {
        rows.push([
            "Trend outcomes".into(),
            t.date.clone(),
            t.outcomes.to_string(),
        ]);
        rows.push(["Trend events".into(), t.date.clone(), t.events.to_string()]);
    }
    rows.extend(
        report
            .definitions
            .iter()
            .map(|d| ["Definitions".into(), "".into(), (*d).into()]),
    );
    rows
}

fn formula_prefix(cell: &str) -> bool {
    let first=cell.trim_start_matches(|c:char| c.is_whitespace() || c.is_control() ||
        matches!(c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{2069}'|'\u{feff}')).chars().next();
    cell.starts_with(['\t', '\r', '\n'])
        || matches!(
            first,
            Some('=' | '+' | '-' | '@' | '＝' | '＋' | '－' | '＠')
        )
}

fn csv_cell(out: &mut String, cell: &str) {
    out.push('"');
    if formula_prefix(cell) {
        out.push('\'');
    }
    for c in cell.chars() {
        if c == '"' {
            out.push('"');
        }
        if !c.is_control() || matches!(c, '\n' | '\r' | '\t') {
            out.push(c);
        }
    }
    out.push('"');
}

fn csv(report: &Report) -> Vec<u8> {
    // The UTF-8 BOM enables Unicode imports in spreadsheet viewers that use a legacy default.
    let mut out = String::from("\u{feff}");
    let mut write_row = |values: &[&str]| {
        for i in 0..HEADERS.len() + 3 {
            if i > 0 {
                out.push(',');
            }
            csv_cell(&mut out, values.get(i).copied().unwrap_or_default());
        }
        out.push_str("\r\n");
    };
    let header = ["Section", "Metric or field", "Value"]
        .into_iter()
        .chain(HEADERS.iter().copied())
        .collect::<Vec<_>>();
    write_row(&header);
    for row in summary_rows(report) {
        write_row(&row.each_ref().map(String::as_str));
    }
    for row in &report.items {
        let record = details(row);
        let fields = ["Details", "", ""]
            .into_iter()
            .chain(record.iter().map(String::as_str))
            .collect::<Vec<_>>();
        write_row(&fields);
    }
    out.into_bytes()
}

fn xml(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t'
            | '\n'
            | '\r'
            | '\u{20}'..='\u{d7ff}'
            | '\u{e000}'..='\u{fffd}'
            | '\u{10000}'..='\u{10ffff}' => out.push(c),
            _ => {}
        }
    }
    out
}

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const CONTENT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const PACKAGE_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const XLSX_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const DOCX_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn archive(entries: &[(&str, &str)]) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, body) in entries {
        zip.start_file(*name, options)
            .map_err(|_| Error::Internal)?;
        zip.write_all(body.as_bytes())
            .map_err(|_| Error::Internal)?;
    }
    Ok(zip.finish().map_err(|_| Error::Internal)?.into_inner())
}

fn root_link(target: &str) -> String {
    format!(
        r#"{XML}<Relationships xmlns="{PACKAGE_REL}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="{target}"/></Relationships>"#
    )
}

fn content_types(parts: &[(&str, &str)]) -> String {
    let mut out = format!(
        r#"{XML}<Types xmlns="{CONTENT_NS}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#
    );
    for (part, kind) in parts {
        let _ = write!(
            out,
            r#"<Override PartName="{part}" ContentType="application/vnd.openxmlformats-officedocument.{kind}+xml"/>"#
        );
    }
    out.push_str("</Types>");
    out
}

fn sheet(
    rows: impl IntoIterator<Item = Vec<String>>,
    widths: &[u8],
    numeric: &[usize],
    filter: Option<(&str, usize)>,
) -> String {
    let mut out = format!(
        r#"{XML}<worksheet xmlns="{XLSX_NS}"><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><cols>"#
    );
    for (i, width) in widths.iter().enumerate() {
        let col = i + 1;
        let _ = write!(
            out,
            r#"<col min="{col}" max="{col}" width="{width}" customWidth="1"/>"#
        );
    }
    out.push_str("</cols><sheetData>");
    for (i, row) in rows.into_iter().enumerate() {
        let number = i + 1;
        let _ = write!(out, r#"<row r="{number}">"#);
        for (j, text) in row.iter().enumerate() {
            let col = (b'A' + j as u8) as char;
            if i > 0
                && numeric.contains(&j)
                && let Ok(value) = text.parse::<i64>()
            {
                let _ = write!(out, r#"<c r="{col}{number}" t="n"><v>{value}</v></c>"#);
            } else {
                // Inline strings are text even when they start with spreadsheet formula characters.
                let _ = write!(
                    out,
                    r#"<c r="{col}{number}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                    xml(text)
                );
            }
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData>");
    if let Some((last, rows)) = filter {
        let _ = write!(out, r#"<autoFilter ref="A1:{last}{rows}"/>"#);
    }
    out.push_str("</worksheet>");
    out
}

fn xlsx(report: &Report) -> Result<Vec<u8>> {
    let types = content_types(&[
        ("/xl/workbook.xml", "spreadsheetml.sheet.main"),
        ("/xl/worksheets/sheet1.xml", "spreadsheetml.worksheet"),
        ("/xl/worksheets/sheet2.xml", "spreadsheetml.worksheet"),
    ]);
    let workbook = format!(
        r#"{XML}<workbook xmlns="{XLSX_NS}" xmlns:r="{REL}"><sheets><sheet name="Summary" sheetId="1" r:id="rId1"/><sheet name="Details" sheetId="2" r:id="rId2"/></sheets></workbook>"#
    );
    let rels = format!(
        r#"{XML}<Relationships xmlns="{PACKAGE_REL}"><Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{REL}/worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#
    );
    let heading = vec!["Section".into(), "Metric or field".into(), "Value".into()];
    let summary = sheet(
        std::iter::once(heading).chain(summary_rows(report).into_iter().map(Vec::from)),
        &[38, 52, 90],
        &[2],
        None,
    );
    let heading = HEADERS.iter().map(|s| (*s).into()).collect();
    let details = sheet(
        std::iter::once(heading).chain(report.items.iter().map(details)),
        &[
            14, 18, 17, 51, 17, 16, 20, 21, 16, 15, 24, 16, 16, 12, 12, 22, 32, 24, 42,
        ],
        &[7, 8, 9],
        Some(("S", report.items.len() + 1)),
    );
    archive(&[
        ("[Content_Types].xml", &types),
        ("_rels/.rels", &root_link("xl/workbook.xml")),
        ("xl/workbook.xml", &workbook),
        ("xl/_rels/workbook.xml.rels", &rels),
        ("xl/worksheets/sheet1.xml", &summary),
        ("xl/worksheets/sheet2.xml", &details),
    ])
}

#[derive(Clone, Copy)]
enum Style {
    Heading,
    Body,
    Detail,
}

fn report_text(report: &Report) -> Vec<(Style, String)> {
    let mut result = vec![(Style::Heading, "Report scope".into())];
    result.extend(
        report
            .metadata
            .iter()
            .map(|(k, v)| (Style::Body, format!("{k} · {v}"))),
    );
    let mut group = "";
    for m in &report.metrics {
        if group != m.group {
            group = &m.group;
            result.push((Style::Heading, m.group.clone()));
        }
        result.push((Style::Body, format!("{} · {}", m.label, m.value)));
    }
    for (heading, entries) in [
        ("Current status distribution", &report.status_distribution),
        (
            "Current priority, severity or risk distribution",
            &report.priority_distribution,
        ),
    ] {
        if !entries.is_empty() {
            result.push((Style::Heading, heading.into()));
            result.extend(entries.iter().map(|e| {
                (
                    Style::Body,
                    format!("{} / {} · {}", label(&e.kind), label(&e.value), e.total),
                )
            }));
        }
    }
    result.push((Style::Heading, "Operational trends".into()));
    result.extend(
        report
            .trend
            .iter()
            .filter(|t| t.outcomes > 0 || t.events > 0)
            .map(|t| {
                (
                    Style::Body,
                    format!(
                        "{} · {} unique outcomes · {} recorded events",
                        t.date, t.outcomes, t.events
                    ),
                )
            }),
    );
    if !report.trend.iter().any(|t| t.outcomes > 0 || t.events > 0) {
        result.push((
            Style::Body,
            "No historical activity in the selected reporting period.".into(),
        ));
    }
    result.push((Style::Heading, "Metric definitions".into()));
    result.extend(
        report
            .definitions
            .iter()
            .map(|d| (Style::Body, (*d).into())),
    );
    result.push((Style::Heading, "Record detail".into()));
    result.push((Style::Body, detail_limit(report)));
    for item in &report.items {
        result.push((
            Style::Detail,
            format!("{} · {}", item.reference, item.title),
        ));
        let values = details(item);
        result.push((
            Style::Body,
            [0, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18]
                .iter()
                .filter(|&&i| i != 2 && !values[i].is_empty())
                .map(|&i| format!("{}: {}", HEADERS[i], values[i]))
                .collect::<Vec<_>>()
                .join(" · "),
        ));
    }
    result
}

fn docx(report: &Report) -> Result<Vec<u8>> {
    let types = content_types(&[("/word/document.xml", "wordprocessingml.document.main")]);
    let mut body = format!(r#"{XML}<w:document xmlns:w="{DOCX_NS}"><w:body>"#);
    let paragraph = |out: &mut String,
                     text: &str,
                     size: u8,
                     bold: bool,
                     color: &str,
                     space: u16,
                     keep: bool| {
        let keep_next = if keep {
            "<w:keepNext/><w:keepLines/>"
        } else {
            ""
        };
        let weight = if bold { "<w:b/>" } else { "" };
        let _ = write!(
            out,
            r#"<w:p><w:pPr>{keep_next}<w:spacing w:before="{space}" w:after="80"/></w:pPr><w:r><w:rPr>{weight}<w:color w:val="{color}"/><w:sz w:val="{size}"/></w:rPr>"#,
        );
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                out.push_str("<w:br/>");
            }
            let _ = write!(
                out,
                r#"<w:t xml:space="preserve">{}</w:t>"#,
                xml(line.trim_end_matches('\r'))
            );
        }
        out.push_str("</w:r></w:p>");
    };
    paragraph(&mut body, "ITOMS REPORT", 22, true, "0F766E", 0, true);
    paragraph(&mut body, &report.title, 42, true, "0F172A", 0, true);
    for (style, text) in report_text(report) {
        match style {
            Style::Heading => paragraph(&mut body, &text, 27, true, "0F766E", 170, true),
            Style::Detail => paragraph(&mut body, &text, 21, true, "0F172A", 110, true),
            Style::Body => paragraph(&mut body, &text, 20, false, "334155", 0, false),
        }
    }
    body.push_str(r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1000" w:right="1000" w:bottom="1000" w:left="1000"/></w:sectPr></w:body></w:document>"#);
    archive(&[
        ("[Content_Types].xml", &types),
        ("_rels/.rels", &root_link("word/document.xml")),
        ("word/document.xml", &body),
    ])
}

fn wrap(text: &str, budget: f32) -> Vec<String> {
    let mut result = Vec::new();
    let mut line = String::new();
    let mut width = 0.0;
    for word in text.split_whitespace() {
        let measure = |c: char| {
            if c.is_ascii() {
                if "MW@%".contains(c) { 1.0 } else { 0.73 }
            } else {
                1.1
            }
        };
        let length = word.chars().map(measure).sum::<f32>();
        if !line.is_empty() {
            if width + 0.55 + length > budget {
                result.push(std::mem::take(&mut line));
                width = 0.0;
            } else {
                line.push(' ');
                width += 0.55;
            }
        }
        for c in word.chars() {
            let size = measure(c);
            if width + size > budget && !line.is_empty() {
                result.push(std::mem::take(&mut line));
                width = 0.0;
            }
            line.push(c);
            width += size;
        }
    }
    if !line.is_empty() {
        result.push(line);
    }
    result
}

const PDF_FONT: &[u8] = include_bytes!("fonts/NotoSansCJKjp-Regular.otf");

fn pdf_text(charmap: &skrifa::charmap::Charmap<'_>, text: &str) -> String {
    let mut visible = String::new();
    for c in text.chars() {
        if matches!(c, '\n' | '\r' | '\t') || charmap.map(c).is_some_and(|id| id.to_u32() != 0) {
            visible.push(c);
        } else {
            let _ = write!(visible, "[U+{:04X}]", u32::from(c));
        }
    }
    visible
}

fn pdf(report: &Report) -> Result<Vec<u8>> {
    use krilla::{color::rgb, paint::Fill};
    use skrifa::{FontRef, MetadataProvider};
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    let face = FontRef::new(PDF_FONT).map_err(|_| Error::Internal)?;
    let charmap = face.charmap();
    let font = FONT
        .get_or_init(|| Font::new(Data::from(PDF_FONT.to_vec()), 0))
        .as_ref()
        .ok_or(Error::Internal)?;
    let settings = PageSettings::from_wh(595.0, 842.0).ok_or(Error::Internal)?;
    let mut doc = Document::new();
    let mut pages = vec![Vec::new()];
    let mut y = 108.0;
    for (style, text) in report_text(report) {
        let (size, leading, gap) = match style {
            Style::Heading => (14.0, 19.0, 11.0),
            Style::Detail => (11.0, 15.0, 7.0),
            Style::Body => (10.0, 14.0, 0.0),
        };
        y += gap;
        let visible = pdf_text(&charmap, &text);
        let lines = visible
            .lines()
            .flat_map(|line| {
                if line.trim().is_empty() {
                    vec![String::new()]
                } else {
                    wrap(line, 505.0 / size)
                }
            })
            .collect::<Vec<_>>();
        // A heading or multiline record title should stay with its first detail line.
        if !matches!(style, Style::Body) && y + leading * lines.len() as f32 + 20.0 > 780.0 {
            pages.push(Vec::new());
            y = 108.0;
        }
        for line in lines {
            if y + leading > 780.0 {
                pages.push(Vec::new());
                y = 108.0;
            }
            if let Some(page) = pages.last_mut() {
                page.push((y, size, style, line));
            }
            y += leading;
        }
    }
    for (number, lines) in pages.into_iter().enumerate() {
        let mut page = doc.start_page_with(settings.clone());
        let mut surface = page.surface();
        let mut draw = |text: &str, x: f32, y: f32, size: f32, color: rgb::Color| {
            surface.set_fill(Some(Fill {
                paint: color.into(),
                ..Default::default()
            }));
            surface.draw_text(
                Point::from_xy(x, y),
                font.clone(),
                size,
                text,
                false,
                TextDirection::Auto,
            );
        };
        let accent = rgb::Color::new(15, 118, 110);
        let dark = rgb::Color::new(15, 23, 42);
        draw("ITOMS REPORT", 45.0, 43.0, 10.0, accent);
        draw(&report.title, 45.0, 72.0, 23.0, dark);
        for (y, size, style, text) in lines {
            draw(
                &text,
                45.0,
                y,
                size,
                if matches!(style, Style::Heading) {
                    accent
                } else {
                    dark
                },
            );
        }
        draw(
            &format!("{} to {} · Asia/Manila", report.from, report.to),
            45.0,
            815.0,
            9.0,
            accent,
        );
        draw(&format!("Page {}", number + 1), 500.0, 815.0, 9.0, accent);
    }
    doc.finish().map_err(|_| Error::Internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spreadsheet_and_xml_escape_controls_and_formula_prefixes() {
        let mut text = String::new();
        csv_cell(&mut text, "\t＝SUM(1,2)");
        assert!(text.starts_with("\"'\t"));
        assert!(formula_prefix(" \u{feff}@example"));
        assert!(!formula_prefix("Department"));
        assert_eq!(xml("記録 < > & \" \x01"), "記録 &lt; &gt; &amp; &quot; ");
    }
}
