using DYMO.LabelAPI;
using DYMO.LabelAPI.Interfaces;
using SkiaSharp;
using ZXing;

internal static class PrintQrValidation
{
    // Decode each object's own final raster. Reading the model's payload or a
    // freshly generated matrix cannot detect lost modules or obscuring objects.
    internal static string? Check(ILabel<ILayoutManager> model, SKBitmap bitmap, SKColor paper,
        Dictionary<string, string> counterMarks)
    {
        if (model.LabelSize.Width <= 0 || model.LabelSize.Height <= 0)
            return "The printer-resolution geometry could not be verified.";
        double xScale = bitmap.Width / (double)model.LabelSize.Width;
        double yScale = bitmap.Height / (double)model.LabelSize.Height;
        var centres = new List<(double X, double Y)>();
        var decodedBars = new List<(double X, double Y, int Top, int Bottom)>();
        var counters = new List<SKRectI>();
        foreach (var code in model.LayoutManager.LabelObjects)
        {
            if (code is not (QRCodeObject or BarcodeObject or ICounterObject)) continue;
            var rect = code.Layout.Rect;
            int left = Math.Clamp((int)Math.Floor(rect.Location.X * xScale), 0, bitmap.Width);
            int top = Math.Clamp((int)Math.Floor(rect.Location.Y * yScale), 0, bitmap.Height);
            int right = Math.Clamp((int)Math.Ceiling((rect.Location.X + rect.Size.Width) * xScale), left, bitmap.Width);
            int bottom = Math.Clamp((int)Math.Ceiling((rect.Location.Y + rect.Size.Height) * yScale), top, bitmap.Height);
            if (right <= left || bottom <= top || (long)(right - left) * (bottom - top) > 1_000_000)
                return $"Cannot verify the printed bounds of '{code.Name}'.";
            if (code is BarcodeObject bars)
            {
                if (!MatchesBars(bitmap, left, top, right, bottom, bars, paper, decodedBars))
                    return $"Barcode '{code.Name}' cannot be read at printer resolution. Check its size, contents and overlap.";
                continue;
            }
            if (code is ICounterObject)
            {
                // Compare only the counter region, independent of batch row text
                // and of the counter's location on variable length labels.
                // Roundoff at the bounds may include a row of blank tape
                // even when the digits themselves are completely covered.
                if (right - left < 5 || bottom - top < 5)
                    return $"Counter '{code.Name}' is too small to verify.";
                var interior = new SKRectI(left + 2, top + 2, right - 2, bottom - 2);
                if (counters.Any(previous => previous.IntersectsWith(interior)))
                    return $"Counter '{code.Name}' overlaps another counter. Move the counters apart to verify each value.";
                counters.Add(interior);
                var mask = Sample(bitmap, left + 2, top + 2, right - 2, bottom - 2, paper);
                if (!mask.Any(b => b < 128) || !mask.Any(b => b >= 128))
                    return $"Counter '{code.Name}' is blank or covered at printer resolution.";
                counterMarks[code.Name] = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(mask));
                continue;
            }
            var qr = (QRCodeObject)code;
            // QR has at least 21 modules per side. A label object's height may
            // exceed its square symbol, so bound work by the shorter side.
            int size = Math.Min(right - left, bottom - top);
            if (size < 21 || !Matches(bitmap, left, top, right, bottom, qr.Data.Text, paper, centres))
                return qr.Data.Text.Any(ch => ch > 127)
                    ? $"QR code '{code.Name}' cannot be verified at printer resolution. Its character encoding may be ambiguous. Try an ASCII value or a larger code."
                    : $"QR code '{code.Name}' cannot be read at printer resolution. Enlarge the code, shorten its contents or use wider tape.";
        }
        return null;
    }

    private static byte[] Sample(SKBitmap bitmap, int left, int top, int right, int bottom, SKColor paper)
    {
        var pixels = new byte[(right - left) * (bottom - top)];
        int i = 0;
        for (int y = top; y < bottom; ++y)
            for (int x = left; x < right; ++x)
            {
                var c = bitmap.GetPixel(x, y);
                int diff = Math.Max(Math.Abs(paper.Red - c.Red), Math.Max(Math.Abs(paper.Green - c.Green), Math.Abs(paper.Blue - c.Blue)));
                pixels[i++] = diff > 96 ? (byte)0 : (byte)255;
            }
        return pixels;
    }

    private static bool MatchesBars(SKBitmap bitmap, int left, int top, int right, int bottom, BarcodeObject bars, SKColor paper,
        List<(double X, double Y, int Top, int Bottom)> decoded)
    {
        var format = bars.BarcodeType switch
        {
            EBarcodeType.Code128Auto => BarcodeFormat.CODE_128,
            EBarcodeType.Code39 => BarcodeFormat.CODE_39,
            EBarcodeType.Ean13 => BarcodeFormat.EAN_13,
            EBarcodeType.Ean8 => BarcodeFormat.EAN_8,
            EBarcodeType.UpcE => BarcodeFormat.UPC_E,
            EBarcodeType.UpcA => BarcodeFormat.UPC_A,
            _ => (BarcodeFormat?)null
        };
        if (format == null) return false;
        int x = Math.Max(0, left - 16), end = Math.Min(bitmap.Width, right + 16);
        var pixels = Sample(bitmap, x, top, end, bottom, paper);
        var reader = new BarcodeReaderGeneric();
        reader.Options.PossibleFormats = new[] { format.Value };
        reader.Options.TryHarder = true;
        var result = reader.Decode(new RGBLuminanceSource(pixels, end - x, bottom - top, RGBLuminanceSource.BitmapFormat.Gray8));
        if (result?.Text != bars.Data.Text || result?.ResultPoints is not { Length: >= 2 } points ||
            points.Any(p => x + p.X < left || x + p.X >= right)) return false;
        // Decoders may choose different scan lines through the very same symbol.
        double cx = x + points.Average(p => p.X), cy = top + points.Average(p => p.Y);
        if (decoded.Any(previous => Math.Abs(cx - previous.X) < 2 &&
            cy >= previous.Top && cy < previous.Bottom && previous.Y >= top && previous.Y < bottom))
            return false;
        decoded.Add((cx, cy, top, bottom));
        return true;
    }

    private static bool Matches(SKBitmap bitmap, int left, int top, int right, int bottom, string payload, SKColor paper,
        List<(double X, double Y)> centres)
    {
        // Include actual surrounding tape so neighbouring ink and clipping
        // affect detection. Never invent a white border or repair missing dots.
        int margin = Math.Clamp(Math.Min(right - left, bottom - top) / 4, 4, 32);
        int sampleLeft = Math.Max(0, left - margin), sampleTop = Math.Max(0, top - margin);
        int width = Math.Min(bitmap.Width, right + margin) - sampleLeft;
        int height = Math.Min(bitmap.Height, bottom + margin) - sampleTop;
        if ((long)width * height > 1_000_000 || string.IsNullOrEmpty(payload)) return false;
        int scale = Math.Min(4, Math.Max(1, 1024 / Math.Max(width, height)));
        var pixels = new byte[width * scale * height * scale];
        for (int y = 0; y < height; y++)
        {
            for (int x = 0; x < width; x++)
            {
                var colour = bitmap.GetPixel(sampleLeft + x, sampleTop + y);
                int difference = Math.Max(Math.Abs(paper.Red - colour.Red),
                    Math.Max(Math.Abs(paper.Green - colour.Green), Math.Abs(paper.Blue - colour.Blue)));
                byte luminance = (byte)(255 - difference);
                Array.Fill(pixels, luminance, (y * width * scale + x) * scale, scale);
            }
            for (int row = 1; row < scale; row++)
                Array.Copy(pixels, y * width * scale * scale, pixels, (y * scale + row) * width * scale, width * scale);
        }
        var source = new RGBLuminanceSource(pixels, width * scale, height * scale, RGBLuminanceSource.BitmapFormat.Gray8);
        var reader = new BarcodeReaderGeneric();
        reader.Options.PossibleFormats = new[] { BarcodeFormat.QR_CODE };
        reader.Options.TryHarder = true;
        var result = reader.Decode(source);
        // Require finder patterns inside this object. A nearby duplicate with
        // the same contents cannot validate a missing or covered symbol.
        if (result?.Text != payload || result.ResultPoints is not { Length: >= 3 } points ||
            !points.All(p => p.X >= (left - sampleLeft) * scale && p.X < (right - sampleLeft) * scale &&
                             p.Y >= (top - sampleTop) * scale && p.Y < (bottom - sampleTop) * scale)) return false;
        double xCentre = sampleLeft + points.Take(3).Average(p => p.X) / scale;
        double yCentre = sampleTop + points.Take(3).Average(p => p.Y) / scale;
        if (centres.Any(c => Math.Abs(c.X - xCentre) < 2 && Math.Abs(c.Y - yCentre) < 2)) return false;
        centres.Add((xCentre, yCentre));
        return true;
    }
}
