"""Language: en-GB. Scan synthetic QR labels using the bridge in an extracted Windows release."""
import argparse
import base64
import json
import subprocess
from pathlib import Path
from xml.etree import ElementTree

import cv2
import numpy as np
import zxingcpp


def request(bridge, action, **fields):
    result = subprocess.run(
        [str(bridge)], input=json.dumps(dict(action=action, **fields), ensure_ascii=False), text=True, encoding="utf-8",
        capture_output=True, timeout=30,
    )
    if result.returncode:
        raise RuntimeError(f"{action} failed: {result.stderr.strip()}")
    return json.loads(result.stdout)


def scan(encoded):
    pixels = cv2.imdecode(np.frombuffer(base64.b64decode(encoded), np.uint8), cv2.IMREAD_COLOR)
    if pixels is None:
        raise ValueError("The bridge returned an invalid preview image.")
    decoded = zxingcpp.read_barcode(pixels, formats=zxingcpp.BarcodeFormat.QRCode)
    if decoded is not None:
        return decoded.text
    ink = (pixels.max(axis=2) < 90).astype(np.uint8)
    x, y, width, height = cv2.boundingRect(ink)
    if not width or not height:
        raise ValueError("The preview contains no QR code.")
    quiet = np.pad(ink[y:y + height, x:x + width], 24)
    # Keep large design previews at native size. Enlarge only printer-dot images
    # so OpenCV can distinguish modules without interpolating their edges.
    scale = max(1, round(220 / max(width, height)))
    sample = cv2.resize(255 - quiet * 255, None, fx=scale, fy=scale, interpolation=cv2.INTER_NEAREST)
    return cv2.QRCodeDetector().detectAndDecode(sample)[0]


def check_multiple(bridge, sdk):
    template = base64.b64encode((sdk / "templates" / "19mm.dymo").read_bytes()).decode()
    def make(name):
        obj = dict(kind="qr", name=name, value=name, xmm=0, ymm=0, widthMm=13, heightMm=13)
        result = request(bridge, "export", templateBase64=template, text="", width=19, objects=[obj])
        return ElementTree.fromstring(base64.b64decode(result["labelBase64"]))

    document = make("FIRST")
    for tag, value in [("HasFixedLength", "True"), ("FixedLengthValue", "3.5"),
                       ("InitialLength", "3.5"), ("DYMORect/Size/Width", "2.67")]:
        document.find(f".//DYMOLabel/{tag}").text = value
    first = document.find(".//QRCodeObject")
    second = make("SECOND").find(".//QRCodeObject")
    document.find(".//LabelObjects").append(second)
    x = second.find("ObjectLayout/DYMOPoint/X")
    native = dict(width=19, nativeTemplate=True, includeDesign=False)
    for x_value, covered in [("1.9", False), (first.findtext("ObjectLayout/DYMOPoint/X"), True)]:
        x.text = x_value
        native["templateBase64"] = base64.b64encode(ElementTree.tostring(document)).decode()
        preview = request(bridge, "preview", **native)
        if covered:
            if "'FIRST'" not in (preview.get("printIssue") or ""):
                raise ValueError("An obscured native QR code needs its own diagnostic.")
            try:
                request(bridge, "export", **native)
            except RuntimeError as error:
                if "FIRST" not in str(error) or "printer resolution" not in str(error):
                    raise
            else:
                raise ValueError("The obscured native code was exported.")
        elif preview.get("printIssue"):
            raise ValueError(preview["printIssue"])
        else:
            request(bridge, "export", **native)
    # Same payload and same position must not pass by finding one code twice.
    for node in second.iter():
        if node.tag != "Name" and node.text == "SECOND":
            node.text = "FIRST"
    native["templateBase64"] = base64.b64encode(ElementTree.tostring(document)).decode()
    issue = request(bridge, "preview", **native).get("printIssue") or ""
    if "SECOND" not in issue:
        raise ValueError(f"Coincident duplicate QR symbols were not identified separately: {issue}")
    print("Separate, covered and identical coincident QR objects checked.")


def check_final_output(bridge, sdk):
    def fields(width):
        template = (sdk / "templates" / f"{width}mm.dymo").read_bytes()
        return dict(templateBase64=base64.b64encode(template).decode(), width=width, text="", includeDesign=False)

    for width in (6, 9, 12, 19):
        for text in ("", "Test"):
            args = fields(width)
            args["text"] = text
            result = request(bridge, "preview", **args)
            if result["hasInk"] != bool(text):
                raise ValueError(f"Incorrect background detection for {width} mm")
    print("Blank and inked controls checked on all four widths.")

    reverse = fields(19)
    tape = ElementTree.fromstring(base64.b64decode(reverse["templateBase64"]))
    tape.find(".//LabelName").text = "19X7-TAPE WHITE/BLACK"
    reverse["templateBase64"] = base64.b64encode(ElementTree.tostring(tape)).decode()
    for objects in ([], [dict(kind="qr", name="QR", value="ITEM-A", xmm=0, ymm=0, widthMm=8.1, heightMm=8.1)],
                    [dict(kind="barcode", name="Bars", value="ABC123", xmm=0, ymm=0, widthMm=35, heightMm=7)]):
        result = request(bridge, "preview", **reverse, objects=objects)
        if result["hasInk"] != bool(objects) or result.get("printIssue"):
            raise ValueError(f"Incorrect white-on-black detection for {objects}: {result.get('printIssue')}")
    print("White-on-black blank, QR and barcode checked.")

    for fmt, payload in [("Code128", "ABC123"), ("Code39", "TEST"), ("Ean8", "96385074"),
                         ("Ean13", "4006381333931"), ("UpcE", "04252614"), ("UpcA", "036000291452")]:
        obj = dict(kind="barcode", name="Extra1", variant=fmt, value=payload, xmm=0, ymm=0, widthMm=35, heightMm=7)
        result = request(bridge, "preview", **fields(9), objects=[obj])
        if result.get("printIssue"):
            raise ValueError(f"{fmt} control: {result['printIssue']}")
    print("All six barcode formats checked.")

    for kind, width in (("barcode", 52), ("counter", 20)):
        obj = dict(kind=kind, name="Extra1", value="ABC123" if kind == "barcode" else "",
                   xmm=0, ymm=0, widthMm=width, heightMm=7)
        pair = [obj, dict(obj, name="Extra2")]
        layout = request(bridge, "inspect-layout", **fields(9), objects=pair)["allLayouts"]
        for index, item in enumerate(layout):
            item.update(AllowOverlap=True, Xmm=0, Ymm=0, Layer=index)
        result = request(bridge, "preview", **fields(9), objects=pair, layout=layout)
        if "Extra2" not in (result.get("printIssue") or ""):
            raise ValueError(f"Coincident {kind} objects missed: {result.get('printIssue')}")
        image = np.zeros((70, width * 10, 3), dtype=np.uint8)
        png = base64.b64encode(cv2.imencode(".png", image)[1]).decode()
        args = fields(9)
        args.update(objects=[obj], image=png)
        layout = request(bridge, "inspect-layout", **args)["allLayouts"]
        for item in layout:
            item.update(AllowOverlap=True, Xmm=0, Ymm=0)
            if item["Name"] == "ImageObject0":
                item.update(WidthMm=width, HeightMm=7, Layer=2)
            elif item["Name"] == "Extra1":
                item.update(Layer=1)
            else:
                item.update(Layer=0, WidthMm=1, HeightMm=5)
        args["layout"] = layout
        result = request(bridge, "preview", **args)
        if kind not in (result.get("printIssue") or "").lower():
            raise ValueError(f"Covered {kind} escaped validation: {result.get('printIssue')}")
        print(f"Covered {kind} blocked.")

    args = fields(9)
    args["text"] = "Café £5"
    exported = request(bridge, "export", **args)
    imported = request(bridge, "import-label", templateBase64=exported["labelBase64"])
    if imported["text"] != args["text"]:
        raise ValueError("Unicode changed in DYMO export")
    doc = ElementTree.fromstring(base64.b64decode(exported["labelBase64"]))
    from copy import deepcopy
    other = deepcopy(doc.find(".//TextObject"))
    other.find("Name").text = "Outside"
    other.find("ObjectLayout/DYMOPoint/X").text = "3"
    doc.find(".//LabelObjects").append(other)
    doc.find(".//HasFixedLength").text = "True"
    doc.find(".//FixedLengthValue").text = "1.57"
    outside = dict(width=9, nativeTemplate=True, templateBase64=base64.b64encode(ElementTree.tostring(doc)).decode())
    result = request(bridge, "preview", **outside)
    if "Outside" not in (result.get("printIssue") or ""):
        raise ValueError(f"Off-canvas text escaped validation: {result.get('printIssue')}")
    print("Unicode round trip and off-canvas text checked.")

    for payload in ("A£5", "Café", "猫"):
        qr = dict(kind="qr", name="UnicodeQR", value=payload, xmm=0, ymm=0, widthMm=13, heightMm=13)
        result = request(bridge, "preview", **fields(19), objects=[qr])
        if result.get("printIssue"):
            if payload != "A£5":
                raise ValueError(result["printIssue"])
            try:
                request(bridge, "export", **fields(19), objects=[qr])
            except RuntimeError as error:
                if "UnicodeQR" not in str(error):
                    raise
            else:
                raise ValueError("Ambiguous Unicode QR was exported")
        elif scan(result["preview"]) != payload:
            raise ValueError("Incorrect Unicode QR payload")
    print("Unicode QR codes decoded or rejected when ambiguous.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("application_folder", type=Path)
    sdk = parser.parse_args().application_folder.resolve() / "sdk"
    bridge = sdk / "DymoBridge.exe"
    check_final_output(bridge, sdk)
    cases = [(6, 4.2, "ITEM-A", False), (9, 5, "ITEM-A", True),
             (9, 7, "ITEM-A", True), (12, 8.1, "ITEM-A", True),
             (19, 13, "https://example.org/B", True)]
    long_payload = "https://example.org/" + "a" * 47
    cases.extend((width, size, long_payload, width == 19)
                 for width, size in [(6, 4.2), (9, 7), (12, 8.1), (19, 14.9)])
    for width, size, payload, printable in cases:
        template = base64.b64encode((sdk / "templates" / f"{width}mm.dymo").read_bytes()).decode()
        obj = dict(kind="qr", name="Extra1", value=payload, xmm=0, ymm=0, widthMm=size, heightMm=size)
        fields = dict(templateBase64=template, text="", width=width, objects=[obj], includeDesign=True)
        preview = request(bridge, "preview", **fields)
        if not printable:
            if not preview.get("printIssue") or not preview.get("preview"):
                raise ValueError(f"Unscannable {width} mm QR needs an editable preview and diagnostic.")
            try:
                request(bridge, "export", **fields)
            except RuntimeError as error:
                if "printer resolution" not in str(error):
                    raise
            else:
                raise ValueError(f"An unscannable {width} mm QR was exported.")
            print(f"{width} mm: unreadable {len(payload)}-character QR rejected at export.")
            continue
        exported = request(bridge, "export", **fields)["labelBase64"]
        data = ElementTree.fromstring(base64.b64decode(exported)).find(".//QRCodeObject/Data")
        if data is None or data.findtext("DataString") != payload:
            raise ValueError(f"Serialised QR data differs on {width} mm tape.")
        request(bridge, "import-label", templateBase64=exported)
        reopened = dict(templateBase64=exported, width=width, text="", nativeTemplate=True,
                        preserveTemplateFormatting=True, includeDesign=True)
        for stage in [fields, reopened]:
            rendered = request(bridge, "preview", **stage)
            if rendered.get("printIssue"):
                raise ValueError(rendered["printIssue"])
            for image in ("preview", "designPreview"):
                if scan(rendered[image]) != payload:
                    raise ValueError(f"Wrong QR payload in {image} on {width} mm tape.")
        print(f"{width} mm: QR payload verified before export and after reopening.")
    check_multiple(bridge, sdk)


if __name__ == "__main__":
    main()
