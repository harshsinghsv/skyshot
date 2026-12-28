// Every page reports what has happened to the test server, which does the scoring.
const report = (o) => fetch("/state", { method: "POST", body: JSON.stringify(o) });
const el = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
document.head.append(el("style", { textContent: `
body{font:16px/1.5 system-ui;margin:0;background:#f5f6f8;color:#15171a}main{max-width:900px;margin:0 auto;padding:24px}
nav{background:#1d2733;padding:12px 24px}nav a{color:#fff;margin-right:20px}
.card{background:#fff;border:1px solid #dde1e6;border-radius:8px;padding:14px 18px;margin:12px 0}
button,input,select,textarea{font:inherit;padding:7px 12px}label{display:block;margin:10px 0}label input:not([type=radio],[type=checkbox]),label select,label textarea{display:block;width:340px}
table{border-collapse:collapse;background:#fff}td,th{border:1px solid #dde1e6;padding:8px 14px;text-align:left}
canvas{display:block;background:#fff;border:1px solid #bbb}` }));

// With ?text in the address the games draw their boards as elements with text in them, as most
// games on the web do, instead of as one picture.
const asText = location.search === "?text";
const board = (canvas, columns, size, cells) => { let b = document.getElementById("board"); if (!b) { b = el("div", { id: "board" }); b.style.cssText = `display:grid;grid-template-columns:repeat(${columns},${size}px);gap:6px`; canvas.replaceWith(b); } b.replaceChildren(...cells.map(([text, label, colour, click]) => { const e = el(click ? "button" : "div", { textContent: text, onclick: click || null }); e.style.cssText = `height:${size}px;background:${colour};font:bold 22px sans-serif;display:grid;place-items:center;padding:0;border:0`; if (label) { e.setAttribute("role", click ? "button" : "img"); e.ariaLabel = label; } return e; })); };
