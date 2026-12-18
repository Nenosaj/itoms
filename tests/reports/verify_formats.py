"""Open and check all four exports produced by the synthetic Rust fixture."""
import csv
import sys
from pathlib import Path

from docx import Document
from openpyxl import load_workbook
from pypdf import PdfReader


def main(directory: Path) -> None:
    expected_title = "=SUM(1,2) – Café 記録"
    def output(extension: str) -> Path:
        return directory / f"synthetic-report.{extension}"

    with output("csv").open(encoding="utf-8-sig", newline="") as handle:
        rows = list(csv.DictReader(handle))
    assert any(row["Metric or field"] == "Tickets resolved" and row["Value"] == "1" for row in rows)
    assert any(row["Title"] == "'" + expected_title for row in rows)
    assert all(None not in row for row in rows)

    workbook = load_workbook(output("xlsx"), read_only=True, data_only=False)
    try:
        assert workbook.sheetnames == ["Summary", "Details"]
        assert any(label == "Tickets resolved" and value == 1 for _, label, value in workbook["Summary"].values)
        assert any(row[3].value == expected_title and row[3].data_type == "s" for row in workbook["Details"].iter_rows())
    finally:
        workbook.close()

    document = Document(output("docx"))
    paragraphs = "\n".join(paragraph.text for paragraph in document.paragraphs)
    assert "ITOMS REPORT" in paragraphs and "Tickets resolved · 1" in paragraphs
    assert expected_title in paragraphs

    pdf = PdfReader(output("pdf"), strict=True)
    pages = " ".join(" ".join(page.extract_text().split()) for page in pdf.pages)
    assert "ITOMS REPORT" in pages and "Tickets resolved" in pages
    assert "Café 記録" in pages
    print(f"CSV, XLSX, DOCX and {len(pdf.pages)}-page PDF opened and verified with matching metrics and Unicode text.")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
