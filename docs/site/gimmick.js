(() => {
  const $ = (s) => document.querySelector(s), $$ = (s) => [...document.querySelectorAll(s)];
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

  // Headline: letters come in left to right, like a playhead going over them.
  window.sweepTitle = () => {
    const chars = [];
    $$("h1 [data-t]").forEach((el) => {
      const t = el.textContent; el.textContent = "";
      for (const c of t) { const s = document.createElement("span"); s.className = "ch"; s.textContent = c; el.appendChild(s); chars.push(s); }
    });
    chars.forEach((s, i) => setTimeout(() => s.classList.add("on"), reduced ? 0 : 250 + i * 55));
  };

  // The app window tilts back and flattens as it scrolls into view.
  const dev = $("#device");
  const onScroll = () => {
    if (!dev) return;
    const r = dev.getBoundingClientRect();
    const p = clamp((innerHeight - r.top) / (innerHeight * 1.1), 0, 1), e = 1 - (1 - p) ** 2;
    dev.style.setProperty("--rot", (reduced || innerWidth < 700 ? 0 : 20 * (1 - e)).toFixed(2) + "deg");
    dev.style.setProperty("--sc", (1.04 - 0.04 * e).toFixed(4));
  };
  addEventListener("scroll", onScroll, { passive: true }); addEventListener("resize", onScroll); onScroll();

  // Numbers count up with a spring when they come into view.
  const tickIO = new IntersectionObserver((es) => es.forEach((en) => {
    if (!en.isIntersecting) return; tickIO.unobserve(en.target);
    const el = en.target, dec = +(el.dataset.dec || 0);
    const to = () => +(el.dataset.tick), fmt = (x) => Math.max(0, x).toLocaleString(undefined, { minimumFractionDigits: dec, maximumFractionDigits: dec });
    if (reduced) return;
    let x = to() === 0 ? 40 : 0, v = 0, last = performance.now();
    const step = (now) => { const dt = Math.min(.032, (now - last) / 1000); last = now;
      v += (-90 * (x - to()) - 18 * v) * dt; x += v * dt; el.textContent = fmt(x);
      if (Math.abs(x - to()) > .01 || Math.abs(v) > .01) requestAnimationFrame(step); else el.textContent = fmt(to()); };
    requestAnimationFrame(step);
  }), { threshold: .6 });
  $$("[data-tick]").forEach((el) => tickIO.observe(el));

  // A soft orange light follows the mouse; cards light up under it.
  addEventListener("pointermove", (e) => {
    document.body.style.setProperty("--mx", e.clientX + "px"); document.body.style.setProperty("--my", e.clientY + "px");
    const sp = $(".spot"); sp.style.setProperty("--mx", e.clientX + "px"); sp.style.setProperty("--my", e.clientY + "px");
  }, { passive: true });
  $$(".grid article, .card, .stats div").forEach((el) => el.addEventListener("pointermove", (e) => {
    const r = el.getBoundingClientRect(); el.style.setProperty("--x", e.clientX - r.left + "px"); el.style.setProperty("--y", e.clientY - r.top + "px");
  }));

  // Fake "music": a few sines, so the bars and the background move without any audio.
  const N = 64, spec = new Float32Array(N);
  let playing = false, t = 0, pos = 0;
  const LEN = 90;
  function fakeSpectrum(time, energy) {
    const beat = Math.pow(Math.max(0, Math.sin(time * Math.PI * 2 * 1.9)), 8);
    for (let i = 0; i < N; i++) {
      const f = i / N;
      const base = (1 - f) * .55 + .15 * Math.sin(time * 3 + i * .45) + .12 * Math.sin(time * 5.3 - i * .9);
      const target = clamp(energy * (base + beat * (1 - f) * .7 + Math.random() * .08), 0, 1);
      spec[i] += (target - spec[i]) * .25;
    }
  }

  // Background: slow bars glowing behind the hero.
  const bg = $("#bgviz"), bgx = bg.getContext("2d");
  function drawBg() {
    const w = bg.width = bg.clientWidth, h = bg.height = bg.clientHeight;
    const bw = w / N;
    for (let i = 0; i < N; i++) {
      const v = spec[(i * 7) % N] * .7 + .08;
      const bh = v * h * .55;
      const g = bgx.createLinearGradient(0, h, 0, h - bh);
      g.addColorStop(0, "rgba(255,90,31,0)"); g.addColorStop(1, "rgba(255,120,50,.22)");
      bgx.fillStyle = g; bgx.fillRect(i * bw + 2, h * .62 - bh, bw - 4, bh);
    }
  }

  // Demo player: visualizer + SoundCloud-style waveform with comments.
  const viz = $("#d-viz"), vx = viz.getContext("2d"), wc = $("#d-wcan"), wx = wc.getContext("2d");
  let mode = "bars";
  $$(".p-viz button").forEach((b) => b.addEventListener("click", () => { mode = b.dataset.v; $$(".p-viz button").forEach((x) => x.classList.toggle("on", x === b)); }));
  const peaks = Array.from({ length: 180 }, (_, i) => clamp(.35 + .35 * Math.sin(i * .21) * Math.sin(i * .043) + .3 * Math.random() * (i > 40 && i < 150 ? 1 : .5), .08, 1));
  const COMMENTS = {
    ja: [[6, "puff", "イントロ最高"], [18, "nightowl", "ここ好き"], [31, "mika", "ドロップくる…"], [44, "kenji", "🔥🔥🔥"], [58, "lofi_cat", "作業用に最適"], [72, "sora", "ループしてる"], [83, "yuu", "またね"]],
    en: [[6, "puff", "love this intro"], [18, "nightowl", "this part"], [31, "mika", "here comes the drop…"], [44, "kenji", "🔥🔥🔥"], [58, "lofi_cat", "perfect for studying"], [72, "sora", "on repeat"], [83, "yuu", "see ya"]],
    ko: [[6, "puff", "인트로 최고"], [18, "nightowl", "여기 좋아"], [31, "mika", "드롭 온다…"], [44, "kenji", "🔥🔥🔥"], [58, "lofi_cat", "작업용으로 딱"], [72, "sora", "무한 반복 중"], [83, "yuu", "또 봐"]],
  };
  const COLORS = ["#ff7a3d", "#ffb24a", "#ff4d6d", "#9b6bff", "#3dc9ff", "#3ddc84", "#ffd23d"];
  const avs = $("#d-avatars"), bubble = $("#d-bubble");
  COMMENTS.ja.forEach((c, i) => { const a = document.createElement("i"); a.style.left = (c[0] / LEN * 100) + "%"; a.style.background = COLORS[i]; avs.appendChild(a); });
  let shown = -1;
  function comments() {
    const lang = document.documentElement.lang in COMMENTS ? document.documentElement.lang : "en";
    const list = COMMENTS[lang];
    let idx = -1;
    list.forEach((c, i) => { if (pos >= c[0] && pos < c[0] + 5) idx = i; });
    if (idx !== shown) {
      shown = idx;
      [...avs.children].forEach((a, i) => a.classList.toggle("hot", i === idx));
      if (idx >= 0) {
        const c = list[idx]; bubble.innerHTML = ""; const b = document.createElement("b"); b.textContent = c[1]; bubble.append(b, c[2]);
        bubble.style.left = Math.min(c[0] / LEN * 100, 78) + "%"; bubble.classList.add("show");
      } else bubble.classList.remove("show");
    }
  }
  function drawWave() {
    const w = wc.width = wc.clientWidth * devicePixelRatio, h = wc.height = 70 * devicePixelRatio;
    const bw = w / peaks.length, played = pos / LEN;
    peaks.forEach((p, i) => {
      const on = i / peaks.length < played, ph = p * h * .72;
      wx.fillStyle = on ? "#ff5a1f" : "rgba(255,255,255,.32)";
      wx.fillRect(i * bw, h * .74 - ph, Math.max(1, bw - 1.5), ph);
      wx.fillStyle = on ? "rgba(255,90,31,.35)" : "rgba(255,255,255,.12)";
      wx.fillRect(i * bw, h * .76, Math.max(1, bw - 1.5), ph * .32);
    });
  }
  function drawViz() {
    const w = viz.width = viz.clientWidth * devicePixelRatio, h = viz.height = 180 * devicePixelRatio;
    vx.clearRect(0, 0, w, h);
    const grad = vx.createLinearGradient(0, h, 0, 0); grad.addColorStop(0, "#ff5a1f"); grad.addColorStop(1, "#ffc06a");
    vx.fillStyle = grad; vx.strokeStyle = grad; vx.lineWidth = 3 * devicePixelRatio; vx.lineCap = "round";
    if (mode === "bars") {
      const bw = w / N;
      for (let i = 0; i < N; i++) { const bh = Math.max(3, spec[i] * h * .95); vx.beginPath(); vx.roundRect(i * bw + bw * .18, h - bh, bw * .64, bh, bw * .3); vx.fill(); }
    } else if (mode === "ring") {
      const cx = w / 2, cy = h / 2, r = h * .24;
      for (let i = 0; i < N * 2; i++) { const a = i / (N * 2) * Math.PI * 2, v = spec[i % N] * h * .26 + 3;
        vx.beginPath(); vx.moveTo(cx + Math.cos(a) * r, cy + Math.sin(a) * r); vx.lineTo(cx + Math.cos(a) * (r + v), cy + Math.sin(a) * (r + v)); vx.stroke(); }
    } else {
      vx.beginPath();
      for (let x = 0; x <= w; x += 4) { const i = Math.floor(x / w * (N - 1)); const y = h / 2 + Math.sin(x * .02 + t * 6) * spec[i] * h * .42; x ? vx.lineTo(x, y) : vx.moveTo(x, y); }
      vx.stroke();
    }
  }
  const fmt = (s) => Math.floor(s / 60) + ":" + String(Math.floor(s % 60)).padStart(2, "0");
  let last = performance.now();
  function frame(now) {
    const dt = (now - last) / 1000; last = now; t += dt;
    if (playing) { pos += dt; if (pos >= LEN) pos = 0; }
    fakeSpectrum(t, playing ? 1 : .25);
    drawBg(); drawViz(); drawWave(); comments();
    $("#d-cur").textContent = fmt(pos);
    requestAnimationFrame(frame);
  }
  const btn = $("#d-play");
  const setPlay = (p) => { playing = p; btn.classList.toggle("playing", p); $("#d-icon").setAttribute("d", p ? "M7 5h4v14H7zM13 5h4v14h-4z" : "M8 5v14l11-7z"); };
  btn.addEventListener("click", () => setPlay(!playing));
  $("#d-wave").addEventListener("click", (e) => { const r = wc.getBoundingClientRect(); pos = clamp((e.clientX - r.left) / r.width, 0, .999) * LEN; setPlay(true); });
  if (!reduced) requestAnimationFrame(frame); else { fakeSpectrum(0, .6); drawViz(); drawWave(); }
})();
