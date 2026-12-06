(() => {
  const REPO = "CaptainJF/SoundPuff";
  const VIDEO = {
    ja: "c531e0e2-8bde-4ed7-a8ac-f7371883e952",
    en: "5c1717cc-eb27-4e09-8958-8314767ff66d",
    ko: "23280f67-3c8a-47ef-9932-7c2c86df0b4a",
  };
  const T = {
    en: {
      nav_features: "Features", nav_tour: "Tour", nav_demo: "Demo", h_get: "Get SoundPuff", get_free: "Free", zip_t: "Portable", zip_s: "Windows · no install", get_note: "Every version updates itself from inside the app.", term_t: "Check your download (PowerShell)", copy: "Copy", copied: "Copied!", term_p: "If the value matches SHA256SUMS.txt in the release, it's the real file.", k_dc: "Community", h_dc: "Chat with us on Discord.", s_dc: "Questions, bug reports and ideas go through the server's tickets. There are 日本語, English and 한국어 channels.", dc_online: "online", dc_join: "Join", st_dl: "Total downloads", st_dl_u: "", k_demo: "Try it", h_demo: "Comments, right on the waveform.", s_demo: "Press play or click the waveform. Just like the app, comments show up at the time they were posted.", nav_video: "How to", nav_faq: "FAQ", nav_dl: "Download",
      badge: "out now", notes: "What's new →",
      h1a: "SoundCloud,", h1b: "without the browser.",
      lead: "SoundPuff is a light SoundCloud app for Windows and Mac, written in Rust. Visualizers, waveform comments, a mini player, and any background you like.",
      dl_win: "Download for Windows", dl_mac: "Download for Mac", source: "View source",
      fine: "Free · Listen without an account · Unofficial (not affiliated with SoundCloud)",
      other_os: "Other platforms", other_win: "Windows version",
      st_size: "Installer size", st_browser_u: "", st_browser: "Browsers bundled inside", st_lang_u: "langs", st_lang: "日本語 · English · 한국어", st_os: "Windows 10/11 · macOS 11+",
      k_feat: "Features", h_feat: "Everything you listen to on SoundCloud, right here.", s_feat: "Feed, likes, playlists and search, in a small, fast native app.",
      f1h: "Visualizers", f1p: "Bars, ring, wave and pulse, tinted by the artwork. 3D spatial sound too.",
      f2h: "Speed and EQ", f2p: "From slowed to nightcore, bass / vocal / treble EQ presets, and crossfade between songs.",
      f3h: "Waveform and comments", f3p: "A SoundCloud-style waveform seek bar, with comments popping up where they were posted.",
      f4h: "Mini player", f4p: "A small wide or square player that stays on top without getting in the way.",
      f5h: "Keeps playing", f5p: "When the queue ends, similar songs play on. Stations are there too.",
      f6h: "Your background", f6p: "Images, GIFs, videos, even Wallpaper Engine wallpapers. Light and dark themes.",
      f7h: "Downloads", f7p: "Save songs to your Music folder and play them from your library any time.",
      f8h: "Discord status", f8p: "Show what you're playing on your Discord profile, hidden while paused if you like.",
      f9h: "Auto update", f9p: "Tells you in the app when a new version is out, and checks it with SHA-256 before swapping.",
      k_np: "Now playing", h_np: "The artwork, big.", s_np: "Up next, description and comments side by side, with a visualizer tinted by the artwork behind.",
      np1: "@mentions and links in comments and descriptions open right away", np2: "Speed, EQ and sleep timer from the menu", np3: "Press V to switch visualizers",
      k_browse: "Discover", h_browse: "Search, and artists.", s_browse: "Search songs, artists and playlists at once. Artist pages list their popular tracks and albums.",
      k_mini: "Mini player", h_mini: "Small, but still all there.", s_mini: "Square fills it with the artwork; wide shows the title big. Both can stay on top and drag anywhere.",
      k_video: "How to", h_video: "SoundPuff in 40 seconds.", s_video: "From download to the basics (with narration).",
      k_dl: "Download", h_dl: "Free, right now.", dl_win_s: "10 / 11 · installer", dl_mac_s: "11 or later · Apple silicon / Intel",
      dl_zip: "Portable Windows version (zip)", dl_all: "All versions",
      k_faq: "FAQ", h_faq: "If something's wrong",
      q1: "\"Windows protected your PC\" shows up", a1: "Click \"More info\", then \"Run anyway\". It appears because the app isn't signed with a paid certificate. All the source is public, and you can check the files with SHA256SUMS.txt.",
      q2: "Mac says it can't be opened", a2: "The first time, right-click the app and choose Open. On macOS 15 and later, press \"Open Anyway\" in System Settings → Privacy & Security.",
      q3: "Do I need to log in?", a3: "No: search and playback work without it. Log in to see your feed, likes, playlists and history.",
      q4: "The window looks wrong", a4: "Press \"Copy debug info\" at the bottom of settings and paste it into a GitHub issue.",
      q5: "Is this the official app?", a5: "No. It's an unofficial app made by an individual, not affiliated with SoundCloud.",
      foot: "An unofficial app, not affiliated with SoundCloud.",
    },
    ko: {
      nav_features: "기능", nav_tour: "화면", nav_demo: "데모", h_get: "SoundPuff 받기", get_free: "무료", zip_t: "포터블", zip_s: "Windows · 설치 없음", get_note: "어느 버전이든 앱 안에서 자동으로 업데이트됩니다.", term_t: "받은 파일 확인하기 (PowerShell)", copy: "복사", copied: "복사됨!", term_p: "표시된 값이 릴리스의 SHA256SUMS.txt와 같으면 정품입니다.", k_dc: "커뮤니티", h_dc: "Discord에서 이야기해요.", s_dc: "질문·버그 제보·요청은 서버의 티켓으로. 日本語·English·한국어 채널이 있습니다.", dc_online: "명 온라인", dc_join: "참가하기", st_dl: "총 다운로드 수", st_dl_u: "회", k_demo: "직접 해 보기", h_demo: "파형 위로, 댓글이 흐른다.", s_demo: "재생을 누르거나 파형을 클릭해 보세요. 앱과 똑같이, 댓글이 달린 시간에 나타납니다.", nav_video: "사용법", nav_faq: "자주 묻는 질문", nav_dl: "다운로드",
      badge: "공개 중", notes: "업데이트 내용 →",
      h1a: "SoundCloud를,", h1b: "브라우저 없이.",
      lead: "SoundPuff는 Rust로 만든 Windows·Mac용 가벼운 SoundCloud 앱입니다. 비주얼라이저, 파형 댓글, 미니 플레이어, 원하는 배경까지.",
      dl_win: "Windows용 다운로드", dl_mac: "Mac용 다운로드", source: "소스 보기",
      fine: "무료 · 계정 없이도 들을 수 있음 · 비공식 앱 (SoundCloud와 무관)",
      other_os: "다른 OS용", other_win: "Windows용",
      st_size: "설치 파일 크기", st_browser_u: "개", st_browser: "안에 들어 있는 브라우저", st_lang_u: "개 언어", st_lang: "日本語 · English · 한국어", st_os: "Windows 10/11 · macOS 11+",
      k_feat: "기능", h_feat: "SoundCloud에서 듣던 건, 전부 여기서.", s_feat: "피드, 좋아요, 플레이리스트, 검색을 작고 빠른 네이티브 앱으로.",
      f1h: "비주얼라이저", f1p: "바·링·파형·펄스. 앨범 아트 색에 맞춰 움직입니다. 입체 음향(3D)도.",
      f2h: "재생 속도와 이퀄라이저", f2p: "슬로우부터 나이트코어까지, 저음·보컬·고음 이퀄라이저, 곡 사이 크로스페이드.",
      f3h: "파형과 댓글", f3p: "SoundCloud다운 파형 탐색 바. 댓글이 달린 시간 위치에 나타납니다.",
      f4h: "미니 플레이어", f4p: "가로형 또는 정사각형의 작은 플레이어. 항상 위에 두고 작업을 방해하지 않습니다.",
      f5h: "계속 재생", f5p: "대기열이 끝나면 비슷한 곡을 자동으로 이어서 재생합니다. 스테이션도 열 수 있어요.",
      f6h: "원하는 배경", f6p: "이미지·GIF·동영상, Wallpaper Engine 배경까지. 라이트·다크 테마도.",
      f7h: "다운로드", f7p: "곡을 음악 폴더에 저장하고 라이브러리에서 언제든 재생.",
      f8h: "Discord 표시", f8p: "듣고 있는 곡을 Discord 프로필에. 일시정지 중에는 숨길 수도 있어요.",
      f9h: "자동 업데이트", f9p: "새 버전이 나오면 앱 안에서 알려 주고, SHA-256으로 확인한 뒤 교체합니다.",
      k_np: "재생 화면", h_np: "앨범 아트를, 크게.", s_np: "다음 곡·설명·댓글을 옆에 나란히, 뒤에서는 앨범 아트 색의 비주얼라이저가 움직입니다.",
      np1: "댓글과 설명의 @멘션과 링크를 바로 열 수 있어요", np2: "메뉴에서 속도·이퀄라이저·취침 타이머", np3: "V 키로 비주얼라이저 전환",
      k_browse: "찾기", h_browse: "검색도, 아티스트도.", s_browse: "곡·아티스트·플레이리스트를 한 번에 검색. 아티스트 페이지에서 인기 곡과 앨범을 볼 수 있습니다.",
      k_mini: "미니 플레이어", h_mini: "작게 해도, 제대로 들을 수 있게.", s_mini: "정사각형은 앨범 아트를 가득, 가로형은 곡 제목을 크게. 둘 다 항상 위에 두고 드래그로 원하는 곳에.",
      k_video: "사용법", h_video: "40초 만에 보는 SoundPuff.", s_video: "다운로드부터 기본 사용법까지 (음성 포함).",
      k_dl: "다운로드", h_dl: "지금 바로 무료로.", dl_win_s: "10 / 11 · 설치 프로그램", dl_mac_s: "11 이상 · Apple 실리콘 / Intel",
      dl_zip: "설치 없는 Windows 버전 (zip)", dl_all: "모든 버전",
      k_faq: "자주 묻는 질문", h_faq: "문제가 있을 때",
      q1: "\"Windows의 PC 보호\"가 나와요", a1: "\"추가 정보\"를 누른 뒤 \"실행\"을 누르세요. 유료 코드 서명을 하지 않아서 나오는 표시입니다. 소스는 모두 공개되어 있고 SHA256SUMS.txt로 파일을 확인할 수 있습니다.",
      q2: "Mac에서 \"열 수 없음\"이 나와요", a2: "처음 한 번만 앱을 우클릭해서 \"열기\"를 선택하세요. macOS 15 이상은 \"시스템 설정 → 개인정보 보호 및 보안\"에서 \"그래도 열기\"를 누릅니다.",
      q3: "로그인이 필요한가요?", a3: "없어도 검색과 재생은 됩니다. 로그인하면 피드·좋아요·플레이리스트·기록을 볼 수 있어요.",
      q4: "화면이 이상할 때는?", a4: "설정 맨 아래의 \"디버그 정보 복사\"를 눌러 GitHub Issues에 붙여 주세요.",
      q5: "공식 앱인가요?", a5: "아니요. 개인이 만든 비공식 앱으로, SoundCloud와는 관계가 없습니다.",
      foot: "SoundCloud와 무관한 비공식 앱입니다.",
    },
  };
  T.ja = { dl_mac: "Mac 版をダウンロード", other_win: "Windows 版はこちら", copied: "コピーしました" };
  document.querySelectorAll("[data-t]").forEach((el) => {
    if (!(el.dataset.t in T.ja)) T.ja[el.dataset.t] = el.textContent;
  });

  const isMac = /Mac/i.test(navigator.platform || navigator.userAgent);
  let lang = localStorage.getItem("lang") || (navigator.language || "ja").slice(0, 2);
  if (!T[lang]) lang = "en";
  let rel = null;

  function setLang(l) {
    lang = l;
    localStorage.setItem("lang", l);
    document.documentElement.lang = l;
    document.querySelectorAll("[data-t]").forEach((el) => {
      const v = T[l][el.dataset.t];
      if (v !== undefined) el.textContent = v;
    });
    document.querySelectorAll(".lang button").forEach((b) => b.classList.toggle("on", b.dataset.lang === l));
    const v = document.getElementById("howto");
    const src = "video/howto-" + l + ".mp4";
    if (v.dataset.src !== src) { v.dataset.src = src; v.src = src; }
    osLabels();
    if (window.sweepTitle) sweepTitle();
  }

  function osLabels() {
    document.getElementById("dl-label").textContent = T[lang][isMac ? "dl_mac" : "dl_win"];
    document.getElementById("dl-other").textContent = T[lang][isMac ? "other_win" : "other_os"];
    document.getElementById(isMac ? "dl-mac" : "dl-win").classList.add("mine");
  }

  // Discord: invite link and people online, from the server widget.
  async function discord() {
    try {
      const w = await (await fetch("https://discord.com/api/guilds/1579012242089971772/widget.json")).json();
      if (w.instant_invite) document.querySelectorAll(".dc-link").forEach((a) => { a.href = w.instant_invite; a.target = "_blank"; a.rel = "noopener"; });
      document.getElementById("dc-online").textContent = w.presence_count ?? "–";
    } catch {}
  }

  // Every download of every release's files, added up.
  async function downloads() {
    let n = 0;
    try {
      for (let page = 1; page < 10; page++) {
        const r = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=100&page=${page}`);
        if (!r.ok) return;
        const list = await r.json();
        list.forEach((x) => (x.assets || []).forEach((a) => { if (!/SHA256|latest\.json/i.test(a.name)) n += a.download_count; }));
        if (list.length < 100) break;
      }
    } catch { return; }
    const el = document.getElementById("st-dl");
    el.dataset.tick = n; el.textContent = n.toLocaleString();
  }

  async function release() {
    try {
      const r = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`);
      if (!r.ok) return;
      rel = await r.json();
    } catch { return; }
    document.querySelector("#ver b").textContent = rel.tag_name;
    document.getElementById("ver").href = rel.html_url;
    const find = (re) => (rel.assets || []).find((a) => re.test(a.name));
    const win = find(/setup.*\.exe$/i), mac = find(/macos.*\.zip$/i), zip = find(/^SoundPuff\.zip$/i);
    const mb = (a) => (a.size / 1048576).toFixed(1) + " MB";
    document.getElementById("get-ver").textContent = rel.tag_name;
    document.getElementById("get-date").textContent = new Date(rel.published_at).toLocaleDateString(lang === "ko" ? "ko-KR" : lang === "en" ? "en-US" : "ja-JP", { year: "numeric", month: "long", day: "numeric" });
    if (win) {
      document.getElementById("dl-win").href = win.browser_download_url;
      document.getElementById("win-size").textContent = mb(win);
      document.getElementById("hash-cmd").textContent = "Get-FileHash .\\" + win.name;
      const st = document.getElementById("st-size"); st.dataset.tick = (win.size / 1048576).toFixed(1); st.textContent = st.dataset.tick;
    }
    if (mac) { document.getElementById("dl-mac").href = mac.browser_download_url; document.getElementById("mac-size").textContent = mb(mac); }
    if (zip) { document.getElementById("dl-zip").href = zip.browser_download_url; document.getElementById("zip-size").textContent = mb(zip); }
    const main = isMac ? mac : win;
    if (main) document.getElementById("dl-main").href = main.browser_download_url;
  }

  document.getElementById("copy-hash").addEventListener("click", (e) => {
    navigator.clipboard.writeText(document.getElementById("hash-cmd").textContent);
    e.target.textContent = T[lang].copied; setTimeout(() => (e.target.textContent = T[lang].copy), 1500);
  });
  document.querySelectorAll(".lang button").forEach((b) => b.addEventListener("click", () => setLang(b.dataset.lang)));
  const top = document.querySelector(".top");
  addEventListener("scroll", () => top.classList.toggle("scrolled", scrollY > 8), { passive: true });
  const io = new IntersectionObserver((es) => es.forEach((e) => e.isIntersecting && (e.target.classList.add("in"), io.unobserve(e.target))), { threshold: 0.12 });
  document.querySelectorAll(".block, .grid article").forEach((el) => { el.classList.add("reveal"); io.observe(el); });

  setLang(lang);
  release();
  downloads();
  discord();
})();
