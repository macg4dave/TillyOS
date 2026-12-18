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

// Drawn on the 16-unit grid of GNOME's symbolic icons, so that edges fall on
// whole pixels beside them.
export const GRID = 16;
const ARROW = {width: 8, height: 10, line: 2};
const ARROW_GAP = 4;
const TIP = {width: 2, height: 4, gap: 1};
const BODY = {width: 28, height: 12, radius: 3};
const TEXT_SIZE = 10;
const TEXT_MARGIN = 1.5;
// As in GNOME's own battery icons.
const EMPTY_OPACITY = 0.35;

/** The width for a height of 1, with or without room for the arrow. */
export function aspectRatio(arrow) {
    const battery = TIP.width + TIP.gap + BODY.width;
    return (arrow ? ARROW.width + ARROW_GAP + battery : battery) / GRID;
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
function drawText(cr, text, font, unit) {
    const layout = PangoCairo.create_layout(cr);
    const description = font.copy();
    description.set_weight(Pango.Weight.BOLD);
    layout.set_text(text, -1);

    const available = (BODY.width - 2 * TEXT_MARGIN) * unit;
    let size = TEXT_SIZE * unit;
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
        (BODY.width * unit - ink.width / Pango.SCALE) / 2 - ink.x / Pango.SCALE,
        (GRID * unit - ink.height / Pango.SCALE) / 2 - ink.y / Pango.SCALE);
    PangoCairo.show_layout(cr, layout);
}

/** An arrow with square ends and corners, as GNOME's symbolic icons have. */
function drawArrow(cr, unit, up) {
    const {width, height, line} = ARROW;
    cr.save();
    cr.scale(unit, unit);
    cr.translate(0, (GRID - height) / 2);
    if (!up) {
        cr.translate(0, height);
        cr.scale(1, -1);
    }
    const middle = width / 2;
    // A 45 degree stroke of this thickness is this tall.
    const tall = line * Math.SQRT2;
    cr.moveTo(middle, 0);
    cr.lineTo(width, middle);
    cr.lineTo(width - tall / 2, middle + tall / 2);
    cr.lineTo(middle + line / 2, tall + line / 2);
    cr.lineTo(middle + line / 2, height);
    cr.lineTo(middle - line / 2, height);
    cr.lineTo(middle - line / 2, tall + line / 2);
    cr.lineTo(tall / 2, middle + tall / 2);
    cr.lineTo(0, middle);
    cr.closePath();
    cr.fill();
    cr.restore();
}

/**
 * Draws on a transparent surface of `height`. `percent` is null if unknown,
 * `arrow` is 'up', 'down' or null, `color` is [r, g, b, a] from 0 to 1 and
 * `font` is a Pango.FontDescription.
 */
export function drawBattery(cr, height, {percent, arrow}, color, font) {
    const [r, g, b, a] = color;
    const unit = height / GRID;
    const width = BODY.width * unit;
    const top = (GRID - BODY.height) / 2 * unit;

    if (arrow) {
        cr.setSourceRGBA(r, g, b, a);
        drawArrow(cr, unit, arrow === 'up');
    }

    // From here on, 0 is the left edge of the battery's body.
    cr.save();
    cr.translate(aspectRatio(arrow !== null) * height - width, 0);
    const body = () => roundedRectangle(cr, 0, top, width, BODY.height * unit, BODY.radius * unit);

    // The empty battery.
    cr.setSourceRGBA(r, g, b, a * EMPTY_OPACITY);
    body();
    cr.fill();

    cr.setSourceRGBA(r, g, b, a * (percent === 100 ? 1 : EMPTY_OPACITY));
    roundedRectangle(cr, -(TIP.gap + TIP.width) * unit, (GRID - TIP.height) / 2 * unit,
        TIP.width * unit, TIP.height * unit, TIP.width / 2 * unit);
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
        drawText(cr, text, font, unit);
        cr.restore();

        // The rest of the percentage, on the empty part.
        cr.save();
        cr.rectangle(0, 0, empty, height);
        cr.clip();
        drawText(cr, text, font, unit);
        cr.restore();
    }
    cr.restore();
}
