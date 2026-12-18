// The battery drawing for the top bar: an arrow for charging (up) or
// discharging (down), then a horizontal battery with its tip on the left. It
// fills from the right to the charge, with the percentage inside.
//
// It uses one colour, the theme's text colour. Where the percentage crosses
// the filled part it is cut out of it, so the bar's own background shows
// through. That keeps it readable at every charge and in every theme.

import Cairo from 'cairo';
import Pango from 'gi://Pango';
import PangoCairo from 'gi://PangoCairo';

// Sizes as a share of the height.
const BODY_WIDTH = 2.1;
const BODY_RADIUS = 0.3;
const TIP_GAP = 0.09;
const TIP_WIDTH = 0.12;
const TIP_HEIGHT = 0.36;
const ARROW_GAP = 0.28;
const ARROW_WIDTH = 0.46;
const ARROW_HEIGHT = 0.62;
const LINE_WIDTH = 0.11;
const TEXT_SIZE = 0.72;
const TEXT_MARGIN = 0.14;
const EMPTY_OPACITY = 0.26;

/** The width for a height of 1, with or without room for the arrow. */
export function aspectRatio(arrow) {
    const battery = BODY_WIDTH + TIP_GAP + TIP_WIDTH;
    return arrow ? battery + ARROW_GAP + ARROW_WIDTH : battery;
}

function roundedRectangle(cr, x, y, width, height, radius) {
    cr.newSubPath();
    cr.arc(x + width - radius, y + radius, radius, -Math.PI / 2, 0);
    cr.arc(x + width - radius, y + height - radius, radius, 0, Math.PI / 2);
    cr.arc(x + radius, y + height - radius, radius, Math.PI / 2, Math.PI);
    cr.arc(x + radius, y + radius, radius, Math.PI, Math.PI * 1.5);
    cr.closePath();
}

/** The percentage, centred by its ink and never wider than the battery. */
function drawText(cr, text, font, bodyWidth, height) {
    const layout = PangoCairo.create_layout(cr);
    const description = font.copy();
    description.set_weight(Pango.Weight.BOLD);
    layout.set_text(text, -1);

    const available = bodyWidth - 2 * TEXT_MARGIN * height;
    let size = TEXT_SIZE * height;
    let ink;
    for (;;) {
        description.set_absolute_size(size * Pango.SCALE);
        layout.set_font_description(description);
        [ink] = layout.get_extents();
        const width = ink.width / Pango.SCALE;
        if (width <= available || size < 1)
            break;
        size *= Math.min(available / width, 0.98);
    }
    cr.moveTo(
        (bodyWidth - ink.width / Pango.SCALE) / 2 - ink.x / Pango.SCALE,
        (height - ink.height / Pango.SCALE) / 2 - ink.y / Pango.SCALE);
    PangoCairo.show_layout(cr, layout);
}

function drawArrow(cr, x, height, up) {
    const width = ARROW_WIDTH * height;
    const line = LINE_WIDTH * height;
    const left = x + line / 2;
    const right = x + width - line / 2;
    const middle = x + width / 2;
    const top = (height - ARROW_HEIGHT * height + line) / 2;
    const bottom = height - top;
    const [tail, head] = up ? [bottom, top] : [top, bottom];
    const barb = head + (up ? 1 : -1) * (right - left) / 2;

    cr.setLineWidth(line);
    cr.setLineCap(Cairo.LineCap.ROUND);
    cr.setLineJoin(Cairo.LineJoin.ROUND);
    cr.moveTo(middle, tail);
    cr.lineTo(middle, head);
    cr.moveTo(left, barb);
    cr.lineTo(middle, head);
    cr.lineTo(right, barb);
    cr.stroke();
}

/**
 * Draws on a transparent surface of `height`. `percent` is null if unknown,
 * `arrow` is 'up', 'down' or null, `color` is [r, g, b, a] from 0 to 1 and
 * `font` is a Pango.FontDescription.
 */
export function drawBattery(cr, height, {percent, arrow}, color, font) {
    const [r, g, b, a] = color;
    const width = Math.round(BODY_WIDTH * height);
    const tipHeight = TIP_HEIGHT * height;
    const tipWidth = TIP_WIDTH * height;

    if (arrow) {
        cr.setSourceRGBA(r, g, b, a);
        drawArrow(cr, 0, height, arrow === 'up');
    }

    // From here on, 0 is the left edge of the battery's body, on a whole pixel.
    cr.save();
    cr.translate(Math.round((aspectRatio(arrow !== null) - BODY_WIDTH) * height), 0);
    const body = () => roundedRectangle(cr, 0, 0, width, height, BODY_RADIUS * height);

    // The empty battery.
    cr.setSourceRGBA(r, g, b, a * EMPTY_OPACITY);
    body();
    cr.fill();

    cr.setSourceRGBA(r, g, b, a * (percent === 100 ? 1 : 0.5));
    roundedRectangle(cr, -TIP_GAP * height - tipWidth, (height - tipHeight) / 2,
        tipWidth, tipHeight, tipWidth / 2);
    cr.fill();

    cr.setSourceRGBA(r, g, b, a);
    if (percent !== null) {
        // On a whole pixel, so that a digit it crosses stays sharp.
        const filled = Math.round(width * Math.min(Math.max(percent, 0), 100) / 100);
        const empty = width - filled;
        const text = `${percent}%`;

        // The filled part, with the percentage cut out of it.
        cr.save();
        cr.rectangle(empty, 0, filled, height);
        cr.clip();
        body();
        cr.fill();
        cr.setOperator(Cairo.Operator.DEST_OUT);
        cr.setSourceRGBA(0, 0, 0, 1);
        drawText(cr, text, font, width, height);
        cr.restore();

        // The rest of the percentage, on the empty part.
        cr.save();
        cr.rectangle(0, 0, empty, height);
        cr.clip();
        drawText(cr, text, font, width, height);
        cr.restore();
    }
    cr.restore();
}
