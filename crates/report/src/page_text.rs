//! Static text of the page template (internal/report/page.go), generated: the template
//! split at its actions, with the JavaScript comments removed as html/template does.

pub(crate) const S: [&str; 146] = [
    // 0
    "<!doctype html>
<html lang=\"de\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>",
    // 1
    " – ",
    // 2
    "</title>
<style>
:root { --court:#1f3a5f; --bg:#f6f7f9; --card:#fff; --text:#16181d; --muted:#5b6070; --line:#e2e4ea; --heim:#d9a400; --gast:#2b2f3a; --warn:#b54708; --ok:#1a7f37; }
@media (prefers-color-scheme: dark) { :root { --bg:#14161a; --card:#1d2026; --text:#f2f3f5; --muted:#a3a8b5; --line:#2e323b; --heim:#f2c230; --gast:#9aa3b5; --warn:#f0a35e; --ok:#57c27a; } }
* { box-sizing:border-box; }
body { margin:0; background:var(--bg); color:var(--text); font:15px/1.5 -apple-system, BlinkMacSystemFont, \"Segoe UI\", Inter, Arial, sans-serif; }
main { max-width:1100px; margin:0 auto; padding:24px 16px 48px; }
header h1 { margin:0; font-size:26px; letter-spacing:-.01em; }
header .sub { color:var(--muted); margin-top:4px; }
.score { font-size:44px; font-weight:700; font-variant-numeric:tabular-nums; margin:12px 0 0; }
section { margin-top:28px; }
h2 { font-size:18px; margin:0 0 10px; }
h3 { font-size:15px; margin:0 0 8px; }
.grid { display:grid; grid-template-columns:repeat(auto-fit, minmax(320px, 1fr)); gap:16px; }
.card { background:var(--card); border:1px solid var(--line); border-radius:10px; padding:16px; overflow-x:auto; }
.heim { border-top:4px solid var(--heim); } .gast { border-top:4px solid var(--gast); }
table { border-collapse:collapse; width:100%; font-variant-numeric:tabular-nums; }
th, td { text-align:left; padding:5px 8px; border-bottom:1px solid var(--line); white-space:nowrap; }
th { color:var(--muted); font-weight:600; font-size:13px; }
td.n, th.n { text-align:right; }
img { width:100%; height:auto; border-radius:6px; display:block; }
.kpis { display:flex; flex-wrap:wrap; gap:8px 20px; margin:6px 0 12px; }
.kpi b { font-size:20px; display:block; font-variant-numeric:tabular-nums; }
.kpi span { color:var(--muted); font-size:13px; }
.muted { color:var(--muted); } .warn { color:var(--warn); } .ok { color:var(--ok); }
.legend { font-size:13px; color:var(--muted); margin-top:6px; }
ul.notes { margin:0; padding-left:18px; } ul.notes li { margin:4px 0; }
.chip, .play-all { font:inherit; font-size:13px; border:1px solid var(--line); background:var(--card); color:var(--text); border-radius:999px; padding:5px 12px; cursor:pointer; }
.chip.on { background:var(--text); color:var(--bg); border-color:var(--text); }
.play-all { margin-left:auto; border-color:var(--text); font-weight:600; }
.chips { display:flex; flex-wrap:wrap; gap:6px; margin-bottom:8px; }
.filters .row { display:flex; align-items:center; gap:10px; flex-wrap:wrap; margin-bottom:6px; }
select { font:inherit; font-size:13px; padding:5px 8px; border-radius:8px; border:1px solid var(--line); background:var(--card); color:var(--text); }
.court-wrap { position:relative; margin-top:8px; border-radius:10px; overflow:hidden; background:var(--court); }
.court-wrap svg { display:block; width:100%; height:auto; }
.court-tag { position:absolute; left:10px; top:8px; font-size:12px; font-weight:700; letter-spacing:.06em; text-transform:uppercase; color:#fff; background:rgba(255,255,255,.16); padding:3px 9px; border-radius:999px; }
.court-clock { position:absolute; right:10px; top:8px; font-size:12px; color:rgba(255,255,255,.8); font-variant-numeric:tabular-nums; }
.court-off { position:absolute; inset:0; display:flex; align-items:center; justify-content:center; color:rgba(255,255,255,.8); font-size:14px; background:rgba(0,0,0,.25); }
.court-off[hidden] { display:none; }
.sim { display:flex; align-items:center; gap:10px; margin-top:8px; } .sim input { flex:1; }
.court-legend .dot { display:inline-block; width:10px; height:10px; border-radius:50%; margin:0 4px 0 10px; vertical-align:-1px; }
.court-legend .dot:first-child { margin-left:0; }
.court-legend .dot { border:1px solid var(--muted); }
.scenes { display:grid; gap:16px; }
.scenes.with-video { grid-template-columns:minmax(0,1.5fr) minmax(0,1fr); align-items:start; }
.player { position:sticky; top:12px; }
.player video { width:100%; border-radius:10px; background:#000; display:block; aspect-ratio:16/9; }
.now { font-size:14px; margin-top:6px; color:var(--muted); }
.scene-list { list-style:none; margin:4px 0 0; padding:0; max-height:70vh; overflow-y:auto; }
.scene { display:grid; grid-template-columns:52px 1fr auto; gap:10px; align-items:center; padding:8px 8px 8px 10px; border-bottom:1px solid var(--line); border-left:4px solid transparent; }
.scene.heim { border-left-color:var(--heim); } .scene.gast { border-left-color:var(--gast); }
.with-video .scene { cursor:pointer; } .with-video .scene:hover { background:var(--bg); }
.scene.current { background:var(--bg); outline:2px solid var(--text); outline-offset:-2px; }
.scene .gt { font-variant-numeric:tabular-nums; font-weight:600; }
.scene .st { font-size:13px; }
.scene[hidden] { display:none; }
a.num { color:inherit; }
@media (max-width:760px) { .scenes.with-video { grid-template-columns:1fr; } .player { top:0; z-index:2; background:var(--bg); padding-bottom:6px; } .scene-list { max-height:none; } }
</style>
</head>
<body><main>
<header>
  <h1>",
    // 3
    " – ",
    // 4
    "</h1>
  <div class=\"sub\">Video ",
    // 5
    "–",
    // 6
    " · nur Rückennummern, keine Namen",
    // 7
    " · <b class=\"warn\">mit Video: nicht weitergeben</b>",
    // 8
    "</div>
  ",
    // 9
    "<div class=\"score\">",
    // 10
    "</div><div class=\"sub\">Stand nach dem letzten erfassten Tor</div>",
    // 11
    "
</header>

<section id=\"szenen\">
  <h2>Szenen</h2>
  <div class=\"scenes",
    // 12
    " with-video",
    // 13
    "\">
    ",
    // 14
    "<div class=\"player\">
      ",
    // 15
    "<video id=\"video\" controls playsinline preload=\"metadata\" src=\"",
    // 16
    "\"></video>
      <div id=\"video-error\" class=\"legend warn\" hidden>Video nicht abspielbar: ",
    // 17
    " – liegt es in iCloud, erst herunterladen.</div>",
    // 18
    "
      ",
    // 19
    "<div class=\"court-wrap\">
        <svg id=\"court\" viewBox=\"-21 -11 42 22\" role=\"img\" aria-label=\"Spielfeld mit Spielerpositionen\"></svg>
        <span class=\"court-tag\" id=\"court-tag\" hidden></span>
        <span class=\"court-clock\" id=\"court-clock\"></span>
        <div class=\"court-off\" id=\"court-off\">Szene antippen</div>
      </div>
      ",
    // 20
    "<div class=\"sim\"><button class=\"chip\" id=\"sim-play\" aria-label=\"Abspielen\">▶</button><input type=\"range\" id=\"sim-seek\" min=\"0\" max=\"1\" step=\"0.01\" value=\"0\" aria-label=\"Zeit in der Szene\"><span class=\"muted\" id=\"sim-time\">0:00</span></div>",
    // 21
    "
      <div class=\"legend court-legend\"><span class=\"dot\" data-role=\"0\"></span>",
    // 22
    " <span class=\"dot\" data-role=\"2\"></span>",
    // 23
    " <span class=\"dot\" data-role=\"1\"></span><span class=\"dot\" data-role=\"3\"></span>Torhüter (blass: außerhalb des Bildes, wo er kurz davor oder danach stand) <span class=\"dot\" data-role=\"4\"></span>Schiri · Trikotfarben wie die Kamera sie sieht",
    // 24
    " · weißer Punkt: Ball (SAM 3.1, mit Weg der letzten Sekunde; unsicher), gestrichelter Kreis: am Ball",
    // 25
    " · weißer Ring: Schütze laut Bericht, Linie: Wurf zum Tor · je Team höchstens 7 (bei Zeitstrafe weniger), fehlende Erkennung überbrückt</div>",
    // 26
    "
      <div class=\"now\" id=\"now\">Szene antippen, um sie abzuspielen.</div>
    </div>",
    // 27
    "
    <div class=\"card list-card\">
      <div class=\"filters\">
        <div class=\"chips\" data-group=\"side\"><button class=\"chip on\" data-v=\"\">Beide</button>",
    // 28
    "<button class=\"chip\" data-v=\"",
    // 29
    "\">",
    // 30
    "</button>",
    // 31
    "</div>
        <div class=\"chips\" data-group=\"kind\"><button class=\"chip on\" data-v=\"\">Alles</button><button class=\"chip\" data-v=\"tor\">Feldtore</button><button class=\"chip\" data-v=\"7m\">7m</button><button class=\"chip\" data-v=\"zeitstrafe\">Zeitstrafen</button><button class=\"chip\" data-v=\"auszeit\">Auszeiten</button></div>
        <div class=\"chips\" data-group=\"zone\"><button class=\"chip on\" data-v=\"\">Jede Zone</button><button class=\"chip\" data-v=\"kreis\">6–9 m</button><button class=\"chip\" data-v=\"rueckraum\">Rückraum</button><button class=\"chip\" data-v=\"aussen\">Außen</button></div>
        <div class=\"row\"><select id=\"number\" aria-label=\"Rückennummer\"><option value=\"\">Alle Nummern</option>",
    // 32
    "<option value=\"",
    // 33
    "\">#",
    // 34
    "</option>",
    // 35
    "</select>
          <span class=\"muted\" id=\"count\"></span>
          ",
    // 36
    "<button class=\"play-all\" id=\"play-all\">▶ Alle nacheinander</button>",
    // 37
    "</div>
      </div>
      <ol class=\"scene-list\" id=\"scenes\">",
    // 38
    "
        <li class=\"scene ",
    // 39
    "\" data-s=\"",
    // 40
    "\" data-e=\"",
    // 41
    "\" data-side=\"",
    // 42
    "\" data-kind=\"",
    // 43
    "7m",
    // 44
    "",
    // 45
    "",
    // 46
    "\" data-zone=\"",
    // 47
    "\" data-n=\"",
    // 48
    "",
    // 49
    "",
    // 50
    "\"",
    // 51
    " data-shot=\"",
    // 52
    "\"",
    // 53
    "",
    // 54
    " tabindex=\"0\" role=\"button\"",
    // 55
    ">
          <span class=\"gt\">",
    // 56
    "</span>
          <span class=\"what\"><b>",
    // 57
    "</b>",
    // 58
    " · #",
    // 59
    "",
    // 60
    "<br><span class=\"muted\">",
    // 61
    "",
    // 62
    " · ",
    // 63
    "",
    // 64
    "",
    // 65
    " · ",
    // 66
    " m",
    // 67
    "</span></span>
          ",
    // 68
    "<span class=\"st\">",
    // 69
    "<span class=\"ok\">gefunden</span>",
    // 70
    "<span class=\"warn\">Ort unsicher</span>",
    // 71
    "<span class=\"muted\">nicht gefunden</span>",
    // 72
    "</span>",
    // 73
    "
        </li>",
    // 74
    "
      </ol>
      <div class=\"legend\">Aus dem Spielbericht; Schütze laut Bericht, im Video ",
    // 75
    " von ",
    // 76
    " gefunden, ",
    // 77
    " an plausibler Wurfposition. Zeitstrafen und Auszeiten über die Spieluhr der Anzeigetafel – Szene beginnt 12 s vor dem Pfiff.</div>
    </div>
  </div>
</section>

<section>
  <h2>Würfe und Torschützen</h2>
  <div class=\"grid\">",
    // 78
    "
    <div class=\"card ",
    // 79
    "\">
      <h3>",
    // 80
    "</h3>
      <div class=\"kpis\">
        <div class=\"kpi\"><b>",
    // 81
    "</b><span>Tore</span></div>
        <div class=\"kpi\"><b>",
    // 82
    " / ",
    // 83
    " / ",
    // 84
    " / ",
    // 85
    "</b><span>6–9 m / Rückraum / Außen / 7m</span></div>
        ",
    // 86
    "<div class=\"kpi\"><b>",
    // 87
    " m</b><span>Ø Wurfentfernung</span></div>",
    // 88
    "
      </div>
      ",
    // 89
    "<img src=\"",
    // 90
    "\" alt=\"",
    // 91
    "\">
      <div class=\"legend\">Angriff nach rechts · rot 6–9 m · gelb Rückraum · grün Außen · weiß 7m · ",
    // 92
    " von ",
    // 93
    " Toren mit Wurfposition</div>",
    // 94
    "
      ",
    // 95
    "<table style=\"margin-top:12px\">
        <tr><th class=\"n\">Nr.</th><th class=\"n\">Tore</th><th class=\"n\">7m</th><th class=\"n\">Ø Entf.</th><th class=\"n\">6–9 m</th><th class=\"n\">Rückr.</th><th class=\"n\">Außen</th></tr>
        ",
    // 96
    "<tr><td class=\"n\"><a class=\"num\" href=\"#szenen\" data-n=\"",
    // 97
    "\">#",
    // 98
    "</a></td><td class=\"n\">",
    // 99
    "</td><td class=\"n\">",
    // 100
    "</td><td class=\"n\">",
    // 101
    "",
    // 102
    " m",
    // 103
    "</td><td class=\"n\">",
    // 104
    "</td><td class=\"n\">",
    // 105
    "</td><td class=\"n\">",
    // 106
    "</td></tr>",
    // 107
    "
      </table>",
    // 108
    "
    </div>",
    // 109
    "
  </div>
</section>

<section>
  <h2>Laufleistung</h2>
  <div class=\"grid\">",
    // 110
    "
    <div class=\"card ",
    // 111
    "\">
      <h3>",
    // 112
    "</h3>
      <table>
        <tr><th class=\"n\">Nr.</th><th class=\"n\">erfasst</th><th class=\"n\">Strecke</th><th class=\"n\">je Minute</th></tr>
        ",
    // 113
    "<tr",
    // 114
    " class=\"warn\"",
    // 115
    "><td class=\"n\">#",
    // 116
    "",
    // 117
    " ?",
    // 118
    "</td><td class=\"n\">",
    // 119
    " min</td><td class=\"n\">",
    // 120
    " km</td><td class=\"n\">",
    // 121
    " m</td></tr>",
    // 122
    "
      </table>
      ",
    // 123
    "<div class=\"legend warn\">„?“: länger erfasst als das Video dauert oder kaum bewegt – die Nummer hängt an mehr als einem Spieler oder an jemandem neben dem Feld.</div>",
    // 124
    "
    </div>",
    // 125
    "
  </div>
</section>

<section>
  <h2>Wo sich die Mannschaften aufhielten</h2>
  <div class=\"grid\">",
    // 126
    "",
    // 127
    "
    <div class=\"card ",
    // 128
    "\"><h3>",
    // 129
    "</h3><img src=\"",
    // 130
    "\" alt=\"",
    // 131
    "\"></div>",
    // 132
    "",
    // 133
    "
  </div>
</section>

<section>
  <h2>Abwehrformationen</h2>
  <div class=\"grid\">",
    // 134
    "
    <div class=\"card ",
    // 135
    "\"><h3>",
    // 136
    " in der Abwehr</h3>
      <table><tr><th>Formation</th><th class=\"n\">Phasen</th><th class=\"n\">Dauer</th></tr>
      ",
    // 137
    "<tr><td>",
    // 138
    "</td><td class=\"n\">",
    // 139
    "</td><td class=\"n\">",
    // 140
    " min</td></tr>",
    // 141
    "</table>
    </div>",
    // 142
    "
  </div>
</section>

<section>
  <h2>Wie belastbar das ist</h2>
  <div class=\"card\"><ul class=\"notes\">
    <li>Torschützen stammen aus dem Spielbericht; das Video liefert nur, wo und wann geworfen wurde. Würfe mit unsicherem Ort fehlen in den Wurfbildern.</li>
    <li>Die Wurfposition ist der Absprung, immer außerhalb des Torraums: beim Lauf in den Kreis die letzte Position vor der 6-m-Linie, sonst eine halbe Sekunde vor der Landung.</li>
    <li>Laufwerte hängen an der Rückennummer. Wird eine Nummer zwei Spielern oder jemandem neben dem Feld zugeordnet, stimmen ihre Werte nicht („?“).</li>
    <li>Geschwindigkeiten und Sprints fehlen: Sprünge im Tracking ergeben Spitzen über 30 km/h, die es in der Jugend nicht gibt. Die Strecke glättet das, die Spitze nicht.</li>
    <li>Fehlwürfe, Paraden, Ballverluste und Assists fehlen: der Spielbericht enthält sie nicht, und das Video allein unterscheidet sie nicht.</li>
    <li>Ballbesitz je Spieler ist nicht enthalten: der Ball wird im Video zu selten sicher erkannt.</li>
  </ul></div>
</section>
<script>
(function () {
  var list = document.getElementById(\"scenes\"), rows = Array.prototype.slice.call(list.children);
  var video = document.getElementById(\"video\"), now = document.getElementById(\"now\");
  var court = ",
    // 143
    ";
  var f = { side: \"\", kind: \"\", zone: \"\", n: \"\" }, queue = null, qi = 0, current = null;
  function visible() { return rows.filter(function (r) { return !r.hidden; }); }
  function apply() {
    rows.forEach(function (r) {
      var d = r.dataset;
      r.hidden = (f.side && d.side !== f.side) || (f.kind && d.kind !== f.kind) ||
        (f.zone && d.zone !== f.zone) || (f.n && d.n !== f.n);
    });
    var n = visible().length;
    document.getElementById(\"count\").textContent = n + (n === 1 ? \" Szene\" : \" Szenen\");
  }
  document.querySelectorAll(\".chips\").forEach(function (g) {
    g.addEventListener(\"click\", function (e) {
      var b = e.target.closest(\".chip\"); if (!b) return;
      g.querySelectorAll(\".chip\").forEach(function (c) { c.classList.toggle(\"on\", c === b); });
      f[g.dataset.group] = b.dataset.v; apply();
    });
  });
  var sel = document.getElementById(\"number\");
  sel.addEventListener(\"change\", function () { f.n = sel.value; apply(); });
  document.querySelectorAll(\"a.num\").forEach(function (a) {
    a.addEventListener(\"click\", function () { sel.value = a.dataset.n; f.n = a.dataset.n; apply(); });
  });
  apply();
  if (!video && !court) return;

  
  var clock;
  if (video) {
    video.addEventListener(\"error\", function () { document.getElementById(\"video-error\").hidden = false; });
    clock = {
      time: function () { return video.currentTime; },
      seek: function (t) { video.currentTime = t; },
      play: function () { video.play(); }, pause: function () { video.pause(); },
      paused: function () { return video.paused; }
    };
  } else {
    var base = 0, started = null;
    clock = {
      time: function () { return started === null ? base : base + (performance.now() - started) / 1000; },
      seek: function (t) { base = t; if (started !== null) started = performance.now(); },
      play: function () { if (started === null) started = performance.now(); },
      pause: function () { base = clock.time(); started = null; },
      paused: function () { return started === null; }
    };
    var simPlay = document.getElementById(\"sim-play\"), simSeek = document.getElementById(\"sim-seek\");
    simPlay.addEventListener(\"click\", function () {
      if (!current) { var v = visible(); if (v.length) play(v[0]); return; }
      if (clock.paused()) {
        if (clock.time() >= parseFloat(current.dataset.e)) clock.seek(parseFloat(current.dataset.s));
        clock.play();
      } else clock.pause();
    });
    simSeek.addEventListener(\"input\", function () {
      if (!current) return;
      var s = parseFloat(current.dataset.s), e = parseFloat(current.dataset.e);
      clock.seek(s + (e - s) * parseFloat(simSeek.value));
    });
  }

  function play(r) {
    if (current) current.classList.remove(\"current\");
    current = r; r.classList.add(\"current\");
    r.scrollIntoView({ block: \"nearest\" });
    now.textContent = r.querySelector(\".gt\").textContent + \" · \" + r.querySelector(\".what b\").textContent +
      (r.dataset.n ? \" · #\" + r.dataset.n : \"\") + (queue ? \"  (\" + (qi + 1) + \"/\" + queue.length + \")\" : \"\");
    clock.seek(parseFloat(r.dataset.s));
    clock.play();
  }
  list.addEventListener(\"click\", function (e) {
    var r = e.target.closest(\".scene\"); if (!r) return;
    queue = null; play(r);
  });
  list.addEventListener(\"keydown\", function (e) {
    if (e.key === \"Enter\" || e.key === \" \") { var r = e.target.closest(\".scene\"); if (r) { e.preventDefault(); queue = null; play(r); } }
  });
  document.getElementById(\"play-all\").addEventListener(\"click\", function () {
    queue = visible(); qi = 0; if (queue.length) play(queue[0]);
  });

  
  var svg = document.getElementById(\"court\"), NS = \"http://www.w3.org/2000/svg\";
  function el(name, attrs, parent) {
    var e = document.createElementNS(NS, name);
    for (var k in attrs) e.setAttribute(k, attrs[k]);
    (parent || svg).appendChild(e); return e;
  }
  var dots = [], shotLine, tag = document.getElementById(\"court-tag\"), off = document.getElementById(\"court-off\"),
    clockEl = document.getElementById(\"court-clock\");
  if (svg) {
    var lines = { fill: \"none\", stroke: \"rgba(255,255,255,.75)\", \"stroke-width\": 0.1 };
    el(\"clipPath\", { id: \"field\" }).appendChild(document.createElementNS(NS, \"rect\"));
    var cr = svg.querySelector(\"#field rect\");
    cr.setAttribute(\"x\", -20); cr.setAttribute(\"y\", -10); cr.setAttribute(\"width\", 40); cr.setAttribute(\"height\", 20);
    el(\"rect\", Object.assign({ x: -20, y: -10, width: 40, height: 20 }, lines));
    el(\"line\", Object.assign({ x1: 0, y1: -10, x2: 0, y2: 10 }, lines));
    [-1, 1].forEach(function (s) {
      var g = 20 * s, sw = s > 0 ? 0 : 1;
      function area(r) {
        return \"M\" + g + \",\" + (-1.5 - r) + \" A\" + r + \" \" + r + \" 0 0 \" + sw + \" \" + (g - r * s) + \",-1.5 L\" +
          (g - r * s) + \",1.5 A\" + r + \" \" + r + \" 0 0 \" + sw + \" \" + g + \",\" + (1.5 + r);
      }
      el(\"path\", Object.assign({ d: area(6) }, lines, { fill: \"rgba(255,255,255,.06)\" }));
      el(\"path\", Object.assign({ d: area(9), \"stroke-dasharray\": \"0.3 0.3\", \"clip-path\": \"url(#field)\" }, lines));
      el(\"line\", Object.assign({ x1: g - 7 * s, y1: -0.5, x2: g - 7 * s, y2: 0.5 }, lines));
      el(\"rect\", Object.assign({ x: s > 0 ? 20 : -21, y: -1.5, width: 1, height: 3 }, lines));
    });
    shotLine = el(\"line\", { stroke: \"#fff\", \"stroke-width\": 0.18, \"stroke-linecap\": \"round\", \"stroke-dasharray\": \"0.5 0.35\", opacity: 0 });
    var trail = el(\"polyline\", { fill: \"none\", stroke: \"rgba(255,255,255,.55)\", \"stroke-width\": 0.14, \"stroke-linecap\": \"round\", \"stroke-linejoin\": \"round\" });
    var ball = el(\"circle\", { r: 0.32, fill: \"#fff\", stroke: \"#16181d\", \"stroke-width\": 0.08, opacity: 0 });
  }
  var fills = ",
    // 144
    ", inks = ",
    // 145
    "; 
  document.querySelectorAll(\".court-legend .dot[data-role]\").forEach(function (e) { e.style.background = fills[+e.dataset.role]; });
  function dot(i) {
    while (dots.length <= i) {
      var g = el(\"g\", {});
      var halo = el(\"circle\", { r: 1.05, fill: \"none\", stroke: \"#fff\", \"stroke-width\": 0.12, \"stroke-dasharray\": \"0.25 0.18\", opacity: 0 }, g);
      var c = el(\"circle\", { r: 0.6 }, g), t = el(\"text\", { \"text-anchor\": \"middle\", \"dominant-baseline\": \"central\", \"font-size\": 0.78, \"font-weight\": 700, \"font-family\": \"inherit\" }, g);
      dots.push({ g: g, c: c, t: t, halo: halo });
    }
    return dots[i];
  }
  function sceneAt(t) {
    if (current && t >= parseFloat(current.dataset.s) - 0.5 && t <= parseFloat(current.dataset.e) + 0.5) return rows.indexOf(current);
    for (var i = 0; i < rows.length; i++) if (t >= parseFloat(rows[i].dataset.s) && t <= parseFloat(rows[i].dataset.e)) return i;
    return -1;
  }
  function draw(t) {
    var i = sceneAt(t), fr = i >= 0 && court ? court[i] : null;
    if (!fr || !fr.length) {
      off.hidden = false; off.textContent = current ? \"Keine Positionen außerhalb der Szenen\" : \"Szene antippen\";
      tag.hidden = true; return;
    }
    off.hidden = true;
    var r = rows[i], k = 0;
    while (k < fr.length - 1 && fr[k + 1].t <= t) k++;
    var a = fr[k], b = fr[Math.min(k + 1, fr.length - 1)], w = b.t > a.t ? Math.min(1, Math.max(0, (t - a.t) / (b.t - a.t))) : 0;
    var next = {};
    for (var j = 0; j < b.p.length; j += 6) next[b.p[j]] = j;
    var num = r.dataset.n, n = 0;
    for (j = 0; j < a.p.length; j += 6) {
      var x = a.p[j + 1], y = a.p[j + 2], role = a.p[j + 3], nr = a.p[j + 4], m = next[a.p[j]];
      if (m !== undefined) { x += (b.p[m + 1] - x) * w; y += (b.p[m + 2] - y) * w; }
      var d = dot(n++), keeper = role === 1 || role === 3, ref = role === 4;
      var shooter = (a.p[j + 5] & 1) === 1, assumed = (a.p[j + 5] & 2) === 2, holds = (a.p[j + 5] & 4) === 4; 
      if (shooter && num) nr = num;
      d.g.setAttribute(\"transform\", \"translate(\" + (x / 10).toFixed(2) + \",\" + (-y / 10).toFixed(2) + \")\");
      d.g.style.display = \"\";
      d.c.setAttribute(\"r\", ref ? 0.45 : 0.75);
      d.c.setAttribute(\"fill\", fills[role]);
      
      d.c.setAttribute(\"stroke\", shooter ? \"#fff\" : inks[role] === \"#ffffff\" ? \"rgba(255,255,255,.75)\" : \"rgba(0,0,0,.45)\");
      d.c.setAttribute(\"stroke-width\", shooter ? 0.25 : 0.1);
      d.c.setAttribute(\"stroke-dasharray\", assumed ? \"0.3 0.2\" : \"\");
      d.g.setAttribute(\"opacity\", assumed ? 0.45 : 1);
      d.halo.setAttribute(\"opacity\", holds ? 0.95 : 0);
      if (shooter) svg.appendChild(d.g); 
      d.t.textContent = ref || !nr ? \"\" : nr;
      d.t.setAttribute(\"fill\", inks[role]);
    }
    for (; n < dots.length; n++) dots[n].g.style.display = \"none\";
    
    if (a.b) {
      var bx = a.b[0], by = a.b[1];
      if (b.b && b !== a) { bx += (b.b[0] - bx) * w; by += (b.b[1] - by) * w; }
      ball.setAttribute(\"cx\", (bx / 10).toFixed(2)); ball.setAttribute(\"cy\", (-by / 10).toFixed(2));
      ball.setAttribute(\"opacity\", 1);
    } else ball.setAttribute(\"opacity\", 0);
    var pts = [];
    for (var q = k; q >= 0 && fr[q].t >= t - 1; q--) {
      if (!fr[q].b) break;
      
      if (q < k && fr[q + 1].b && Math.hypot(fr[q].b[0] - fr[q + 1].b[0], fr[q].b[1] - fr[q + 1].b[1]) > 25) break;
      pts.push((fr[q].b[0] / 10).toFixed(2) + \",\" + (-fr[q].b[1] / 10).toFixed(2));
    }
    trail.setAttribute(\"points\", pts.length > 1 ? pts.join(\" \") : \"\");
    svg.appendChild(trail); svg.appendChild(ball);
    
    var shot = r.dataset.shot ? r.dataset.shot.split(\" \").map(parseFloat) : null;
    if (shot && t >= shot[0] - 0.3 && t <= shot[0] + 2.5) {
      shotLine.setAttribute(\"x1\", shot[1]); shotLine.setAttribute(\"y1\", -shot[2]);
      shotLine.setAttribute(\"x2\", shot[3]); shotLine.setAttribute(\"y2\", 0);
      shotLine.setAttribute(\"opacity\", 0.9);
    } else shotLine.setAttribute(\"opacity\", 0);
    tag.hidden = false; tag.textContent = r.querySelector(\".what b\").textContent;
  }
  function fmt(s) { s = Math.max(0, s); return Math.floor(s / 60) + \":\" + (\"0\" + Math.floor(s % 60)).slice(-2); }
  function tick() {
    var t = clock.time();
    if (current) {
      var e = parseFloat(current.dataset.e), s = parseFloat(current.dataset.s);
      if (queue && t >= e) {
        qi++;
        if (qi < queue.length) { play(queue[qi]); t = clock.time(); } else { queue = null; clock.pause(); }
      } else if (!video && t >= e && !clock.paused()) { clock.pause(); clock.seek(e); t = e; }
      if (!video) {
        document.getElementById(\"sim-seek\").value = Math.min(1, Math.max(0, (t - s) / (e - s)));
        document.getElementById(\"sim-time\").textContent = fmt(t - s) + \" / \" + fmt(e - s);
        document.getElementById(\"sim-play\").textContent = clock.paused() ? \"▶\" : \"❚❚\";
      }
    }
    if (svg) { draw(t); clockEl.textContent = current ? current.querySelector(\".gt\").textContent : \"\"; }
    requestAnimationFrame(tick);
  }
  requestAnimationFrame(tick);
})();
</script>
</main></body></html>
",
];
