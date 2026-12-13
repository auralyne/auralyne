// Markdown rendering with LaTeX (KaTeX) support.
// Math expressions are extracted BEFORE marked.parse so they are never
// mangled by markdown rules, then rendered via KaTeX afterwards.
import { marked } from 'marked';
import katex from 'katex';
import 'katex/dist/katex.min.css';

// Split text into fenced-code and normal segments so math inside
// code blocks is never touched.
function splitCodeSegments(text) {
    const parts = [];
    const re = /(```[\s\S]*?(?:```|$)|~~~[\s\S]*?(?:~~~|$))/g;
    let last = 0;
    let m;
    while ((m = re.exec(text)) !== null) {
        if (m.index > last) parts.push({ code: false, text: text.slice(last, m.index) });
        parts.push({ code: true, text: m[0] });
        last = m.index + m[0].length;
    }
    if (last < text.length) parts.push({ code: false, text: text.slice(last) });
    return parts;
}

function isEscaped(text, pos) {
    let backslashes = 0;
    let i = pos - 1;
    while (i >= 0 && text[i] === '\\') {
        backslashes++;
        i--;
    }
    return backslashes % 2 === 1;
}

// Extract display ($$..$$, \[..\]) and inline (\(..\), $..$) math from a
// non-code text segment, replacing them with @@KMATHn@@ placeholders.
function extractMath(text, store) {
    let out = '';
    let i = 0;
    const n = text.length;

    const push = (tex, display) => {
        const idx = store.length;
        store.push({ tex, display });
        out += `@@KMATH${idx}@@`;
    };

    while (i < n) {
        // Display math: $$...$$ (multi-line allowed)
        if (text.startsWith('$$', i) && !isEscaped(text, i)) {
            const end = text.indexOf('$$', i + 2);
            if (end > i + 2) {
                push(text.slice(i + 2, end).trim(), true);
                i = end + 2;
                continue;
            }
        }
        // Display math: \[ ... \]
        if (text.startsWith('\\[', i)) {
            const end = text.indexOf('\\]', i + 2);
            if (end > i + 2) {
                push(text.slice(i + 2, end).trim(), true);
                i = end + 2;
                continue;
            }
        }
        // Inline math: \( ... \)
        if (text.startsWith('\\(', i)) {
            const end = text.indexOf('\\)', i + 2);
            if (end > i + 2) {
                push(text.slice(i + 2, end).trim(), false);
                i = end + 2;
                continue;
            }
        }
        // Inline math: $...$  (not $$, not escaped, content sane)
        if (text[i] === '$' && !isEscaped(text, i) && text[i + 1] !== '$') {
            // opening $ must be followed by a non-space char
            if (i + 1 < n && !/\s/.test(text[i + 1])) {
                let j = i + 1;
                let found = -1;
                while (j < n) {
                    if (text[j] === '$' && text[j + 1] !== '$' && !isEscaped(text, j)) {
                        const before = text[j - 1];
                        // closing $ must be preceded by a non-space char
                        if (before && !/\s/.test(before)) {
                            found = j;
                            break;
                        }
                    }
                    j++;
                }
                if (found > i + 1) {
                    const content = text.slice(i + 1, found);
                    // reject obvious non-math (e.g. currency "costs $5 and $10")
                    // require at least one letter, digit, backslash or operator char
                    if (/[a-zA-Z0-9\\^_=+\-*/()[\]{}]/.test(content) && !content.includes('\n\n')) {
                        push(content.trim(), false);
                        i = found + 1;
                        continue;
                    }
                }
            }
        }
        out += text[i];
        i++;
    }
    return out;
}

function renderMath(tex, display) {
    try {
        // Strict rendering: throws on invalid LaTeX so we can fall back
        // to a readable code span instead of KaTeX's red error markup.
        return katex.renderToString(tex, {
            displayMode: display,
            throwOnError: true,
            strict: false,
            output: 'html',
        });
    } catch (e) {
        return `<code class="katex-fallback">${escapeHtml(tex)}</code>`;
    }
}

function escapeHtml(s) {
    return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

/**
 * Render markdown text to HTML with LaTeX math support.
 * Handles: $...$ and \(...\) inline, $$...$$ and \[...\] display blocks.
 * Code fences are protected - math inside them is never interpreted.
 */
export function renderMarkdown(text) {
    if (!text) return '';
    const store = [];
    const segments = splitCodeSegments(text);
    const processed = segments
        .map((seg) => (seg.code ? seg.text : extractMath(seg.text, store)))
        .join('');

    let html = marked.parse(processed);

    // Replace placeholders with rendered KaTeX
    for (let i = 0; i < store.length; i++) {
        const rendered = renderMath(store[i].tex, store[i].display);
        html = html.split(`@@KMATH${i}@@`).join(rendered);
    }
    return html;
}

/**
 * Balance markdown table column widths by content weight.
 *
 * The chat CSS renders <table> as display:block with an anonymous inner
 * table box, so the browser's auto layout lets a single long cell (e.g. a
 * book title) swallow the whole width and starve the other columns.
 * This pass measures each column's text volume and pins proportional
 * pixel widths on the first row's cells, which auto table layout honors.
 * Cells wrap anywhere, so no column is forced wider than its share.
 *
 * Call AFTER the rendered HTML has been inserted into the DOM.
 */
export function fitTables(root) {
    if (!root || typeof root.querySelectorAll !== 'function') return;
    const tables = root.matches && root.matches('table')
        ? [root, ...root.querySelectorAll('table')]
        : Array.from(root.querySelectorAll('table'));

    tables.forEach((table) => {
        const rows = Array.from(table.querySelectorAll('tr'));
        if (rows.length === 0) return;
        const colCount = Math.max(...rows.map((r) => r.cells.length));
        if (colCount < 2) return;

        // Skip nested tables: their rows were already counted by the parent.
        const isNested = rows.some((r) => r.closest('table') !== table);
        if (isNested) return;

        // Available width: the <table> element itself is display:block at
        // 100% of its container, so clientWidth is the real budget.
        const avail = table.clientWidth || table.parentElement?.clientWidth || 0;
        if (avail < 80) return;

        // Per-column text weight: sum of cell text lengths, capped so one
        // giant cell cannot take more than its fair share.
        const weights = new Array(colCount).fill(1);
        rows.forEach((row) => {
            Array.from(row.cells).forEach((cell, i) => {
                const len = (cell.textContent || '').replace(/\s+/g, ' ').trim().length;
                weights[i] += Math.min(len, 600);
            });
        });
        const total = weights.reduce((a, b) => a + b, 0);

        // Rule: no column may exceed its equal share + 20% (and none may
        // drop below ~55% of it). Base = 40% uniform + 60% proportional,
        // then clamp and redistribute the remainder over several passes so
        // the widths still fill the container. Adapted automatically to
        // the number of columns (uniform share = avail / colCount).
        const uniform = avail / colCount;
        const lo = Math.max(40, uniform * 0.55);
        const hi = Math.max(uniform * 1.2, lo + 8);
        let px = weights.map((w) => uniform * 0.4 + (w / total) * avail * 0.6);

        for (let pass = 0; pass < 4; pass++) {
            const sum = px.reduce((a, b) => a + b, 0);
            const diff = avail - sum;
            if (Math.abs(diff) < 2) break;
            const idxs = [];
            for (let i = 0; i < px.length; i++) {
                if (diff > 0 ? px[i] < hi - 0.5 : px[i] > lo + 0.5) idxs.push(i);
            }
            if (idxs.length === 0) break;
            if (diff > 0) {
                const wsum = idxs.reduce((a, i) => a + weights[i], 0) || idxs.length;
                idxs.forEach((i) => {
                    px[i] = Math.min(hi, px[i] + (diff * weights[i]) / wsum);
                });
            } else {
                idxs.forEach((i) => {
                    px[i] = Math.max(lo, px[i] + diff / idxs.length);
                });
            }
        }

        const finalPx = px.map((v) => Math.round(Math.max(lo, Math.min(hi, v))));

        // Pin widths on every row's cells (auto layout uses them as the
        // column size hint; first row alone is not always enough when
        // header/body cell counts differ).
        rows.forEach((row) => {
            Array.from(row.cells).forEach((cell, i) => {
                if (i < finalPx.length) cell.style.width = finalPx[i] + 'px';
            });
        });
    });
}
