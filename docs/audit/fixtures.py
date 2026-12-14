"""Generate original, deterministic test PDFs without client data or external assets."""
import argparse
from pathlib import Path


def stream(data, extra=""):
    return (f"<< {extra} /Length {len(data)} >>\nstream\n".encode()
            + data + b"\nendstream")


def generate(path, count, scan=False):
    # Leave any existing file intact. A scan contains one unique 1 MiB image per sheet.
    with path.open("xb") as out:
        offsets = []

        def obj(data):
            offsets.append(out.tell())
            out.write(f"{len(offsets)} 0 obj\n".encode())
            out.write(data)
            out.write(b"\nendobj\n")

        out.write(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
        obj(b"<< /Type /Catalog /Pages 2 0 R >>")
        stride = 3 if scan else 2
        kids = " ".join(f"{4+i*stride} 0 R" for i in range(count))
        obj(f"<< /Type /Pages /Count {count} /Kids [{kids}] /MediaBox [0 0 612 792] >>".encode())
        obj(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        for i in range(count):
            n = 4 + i * stride
            image = f"/XObject << /I {n+2} 0 R >>" if scan else ""
            boxes = "/CropBox [24 24 588 768] /Rotate 90" if scan and i == count-1 else ""
            obj((f"<< /Type /Page /Parent 2 0 R /Contents {n+1} 0 R {boxes} "
                 f"/Resources << /Font << /F1 3 0 R >> {image} >> >>").encode())
            drawing = "q 480 0 0 480 60 100 cm /I Do Q 0 0 12 12 re f " if scan else ""
            obj(stream((drawing + f"BT /F1 18 Tf 100 620 Td (PDF-MATs {i+1} of {count}) Tj ET").encode()))
            if scan:
                data = bytes((j+i) % 256 for j in range(1024)) * 1024
                data = i.to_bytes(4, "big") + data[4:]
                obj(stream(data, "/Type /XObject /Subtype /Image /Width 1024 /Height 1024 /ColorSpace /DeviceGray /BitsPerComponent 8"))
        xref = out.tell()
        out.write(f"xref\n0 {len(offsets)+1}\n0000000000 65535 f \n".encode())
        for offset in offsets:
            out.write(f"{offset:010} 00000 n \n".encode())
        out.write(f"trailer\n<< /Root 1 0 R /Size {len(offsets)+1} >>\nstartxref\n{xref}\n%%EOF\n".encode())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--large", action="store_true", help="Include about 911 MiB of scan data")
    parser.add_argument("--ci", action="store_true", help="Generate only the ten-page scan")
    args = parser.parse_args()
    args.directory.mkdir(parents=True, exist_ok=True)
    if args.ci:
        generate(args.directory / "scan-10.pdf", 10, True)
        raise SystemExit(0)
    for pages in [49, 50, 51, 100, 500, 1000]:
        generate(args.directory / f"labels-{pages}.pdf", pages)
    for pages in ([1, 10, 50, 100, 250, 500] if args.large else [1]):
        generate(args.directory / f"scan-{pages}.pdf", pages, True)
