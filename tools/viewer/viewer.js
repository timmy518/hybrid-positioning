"use strict";

(() => {
  const $ = id => document.getElementById(id);
  const pageSize = 8;
  const embedded = typeof hpBinary !== "undefined" && typeof HPWeb !== "undefined";
  let computed = false;
  let ko = false;
  let rows = [], index = 0, page = -1, key = "msl", demo = false;
  let layout, play, hitXY, hitZ, issue;
  let request = 0;

  const words = {
    compute: ["Run raw observations offline", "원본 관측값 직접 계산"],
    mode: ["Input mode", "입력 모드"], independent: ["Independent", "독립 측위"],
    device: ["Device GNSS", "단말 GNSS"], system: ["System", "시스템 위치"],
    run: ["Open input", "입력 열기"], speed: ["Confirmation speed (m/s, 0 off)", "연속 확인 속도 (m/s, 0 해제)"],
    input: ["Invalid observation on line", "관측값 오류 · 줄 번호"],
    policy: ["Use a nonnegative confirmation speed.", "0 이상의 확인 속도를 입력하세요."],
    loadOutput: ["Open output", "출력 열기"], tryXYZ: ["Try XYZ", "XYZ 예제"],
    xyzExample: ["Four observations", "관측값 네 개"],
    viewer: ["Replay viewer", "기록 뷰어"], offline: ["Offline", "오프라인"], language: ["Language", "언어"],
    ramp: ["Parking ramp", "주차장 경사로"], synthetic: ["Synthetic demo", "합성 예제"],
    local: ["Local replay", "로컬 기록"], emptyTitle: ["Replay viewer", "기록 뷰어"],
    clear: ["Clear", "비우기"], demo: ["Load demo", "예제 보기"], open: ["Open JSONL", "JSONL 열기"],
    blank: ["Open hp-replay output or load the synthetic demo.", "hp-replay 출력 파일을 열거나 합성 예제를 불러오세요."],
    hint: ["Drop one hp-replay output file anywhere · Schema 2 · Local processing only",
      "hp-replay 출력 파일 하나를 여기에 놓으세요 · 스키마 2 · 기기 안에서만 처리"],
    drop: ["Drop one JSONL file to open it", "JSONL 파일 하나를 놓으세요"],
    path: ["Local path", "로컬 경로"], height: ["Height", "높이"], relative: ["Relative", "상대"],
    plane: ["East / North · m", "동 / 북 · m"], heightHelp: ["Height by event. Use the slider to inspect.", "이벤트별 높이. 슬라이더로 탐색하세요."],
    pathHelp: ["East and north in the selected segment. Use the slider to inspect.", "선택한 구간의 동쪽 및 북쪽 변위. 슬라이더로 탐색하세요."],
    error: ["Error bound", "오차 한계"], selected: ["Selected", "선택"], sample: ["Reading", "측정값"],
    repeat: ["Retained", "이전 값"], gap: ["Gap", "공백"], cursor: ["Select event", "이벤트 선택"],
    time: ["Elapsed · s", "경과 시간 · 초"], ordinal: ["Event #", "이벤트 번호"],
    prev: ["Previous event", "이전 이벤트"], next: ["Next event", "다음 이벤트"],
    play: ["Play events", "이벤트 재생"], pause: ["Pause", "일시 정지"],
    events: ["Event timeline", "이벤트 목록"], total: ["events", "개 이벤트"], order: ["File order", "파일 순서"],
    received: ["Received · ms", "수신 · ms"], measured: ["Measured · ms", "측정 · ms"],
    origin: ["Origin · ms", "기준 · ms"], source: ["Source", "출처"], reason: ["Event result", "이벤트 판정"],
    zReason: ["Z reason", "Z 사유"], earlier: ["Earlier", "이전"], later: ["Later", "다음"],
    event: ["Event", "이벤트"], area: ["Candidate area", "후보 영역"],
    confirmed: ["Confirmed", "확인"], estimated: ["Estimated", "추정"], unknown: ["Unknown", "미확인"],
    held: ["Held", "보류"], disabled: ["Disabled", "비활성"], candidate: ["Candidate", "후보"],
    sync: ["In sync", "동기화"], separate: ["Unsynced", "시각 불일치"], noPair: ["No XY/Z pair", "한 축 이상 없음"],
    timeOnly: ["Time sync only", "시각만 일치"],
    different: ["XY and Z are close in time but lack a common origin. Keep relative coordinates separate.",
      "XY와 Z의 측정 시각은 가깝지만 공통 기준점이 없습니다. 상대 좌표를 따로 해석하세요."],
    gapXY: ["No local position at this event", "이 이벤트에 로컬 위치 없음"],
    gapZ: ["No readings for this height channel", "해당 높이 측정값 없음"],
    east: ["East", "동쪽"], north: ["North", "북쪽"], up: ["Relative height", "상대 높이"],
    msl: ["Mean sea level", "해발고도"], unavailable: ["Unavailable", "값 없음"],
    revoked: ["Permission withdrawn. Earlier rows remain in this file.", "권한이 철회됐습니다. 이 파일의 이전 기록은 남습니다."],
    caution: ["Read XY and Z separately. Their measurement times are outside the sync window.",
      "측정 시각 차이가 동기화 범위를 넘었습니다. XY와 Z를 따로 해석하세요."],
    snapshot: ["Reasons describe decisions. A retained reading keeps its original measurement time.",
      "사유는 판정 결과입니다. 이전 값이 유지되면 측정 시각도 그대로입니다."],
    format: ["Expected hp-replay schema 2 decisions. Check line", "hp-replay 스키마 2 출력 형식과 맞지 않는 줄"],
    empty: ["The file contains no decisions.", "파일에 판정 기록이 없습니다."],
    limit: ["Open up to 16 MiB and 20,000 events.", "16 MiB, 이벤트 20,000개까지 열 수 있습니다."],
    one: ["Choose one file.", "파일 하나를 선택하세요."],
    read: ["Unable to read the file. Use UTF-8.", "파일을 읽을 수 없습니다. UTF-8 파일을 사용하세요."],
    loading: ["Reading local file…", "로컬 파일을 읽는 중…"]
  };
  const t = word => words[word][Number(ko)];
  const set = (id, text) => { $(id).textContent = text; };
  const elem = (type, text, cls = "") => {
    const node = document.createElement(type);
    node.textContent = text;
    node.className = cls;
    return node;
  };
  const label = (node, text) => {
    node.setAttribute("aria-label", text);
    node.title = text;
  };
  function m(n) {
    if (n == null) return "—";
    // A small positive error should never look like a bound of zero.
    const scientific = Math.abs(n) >= 1e6 || (n !== 0 && Math.abs(n) < 0.005);
    return (scientific ? n.toExponential(3) : n.toFixed(2)) + " m";
  }
  const chip = state => elem("span", t(state), "chip " + state);
  const elapsed = row => Replay.seconds(row.received - rows[0].received) + " s";

  function language(useKo) {
    ko = useKo;
    document.documentElement.lang = ko ? "ko" : "en";
    document.title = t("viewer") + " · Hybrid Positioning";
    $("en").setAttribute("aria-pressed", !ko);
    $("ko").setAttribute("aria-pressed", ko);
    document.querySelectorAll("[data-t]").forEach(n => { n.textContent = t(n.dataset.t); });
    document.querySelectorAll("[data-label]").forEach(n => label(n, t(n.dataset.label)));
    label($("msl"), t("msl"));
    page = -1;
    render();
  }

  function showIssue(error) {
    issue = error;
    $("error").hidden = !error;
    $("clear").disabled = !rows.length && !error;
    set("error", error ? t(error.message) + (error.line ? " " + error.line : "") : "");
  }

  function fields(dl, entries) {
    dl.replaceChildren();
    for (const [name, value] of entries) {
      dl.append(elem("dt", t(name)), elem("dd", value ?? "—"));
    }
  }

  function inspect(row) {
    set("selection", t("event") + " #" + row.line);
    const status = row.sync === null ? "noPair" : !row.sync ? "separate" : row.sameOrigin ? "sync" : "timeOnly";
    set("sync", t(status));
    $("sync").className = "chip " + (status === "noPair" ? "unknown" : status === "sync" ? "good" : "warn");
    const point = demo && status === "sync" ? [row.xy.east, row.xy.north, row.z.up] : row.xyz;
    set("xyz", "XYZ   " + (point ? point.map(m).join("  /  ") : "—"));
    const timing = [["received", row.received], ["measured", row.measured], ["reason", row.reason]];
    if (row.area !== null) timing.push(["area", row.area]);
    fields($("timing"), timing);
    $("axes").replaceChildren();
    for (const axis of ["xy", "z"]) {
      const p = row[axis];
      const xy = axis === "xy";
      const box = elem("div", "");
      const pair = elem("div", "", "pair");
      pair.append(elem("strong", axis.toUpperCase()), chip(xy ? row.state : row.zState),
        elem("span", xy ? "" : row.zReason, "mono"));
      box.append(pair);
      if (p) {
        const dl = elem("dl", "");
        const numbers = xy ? [["east", m(p.east)], ["north", m(p.north)]] : [["msl", m(p.msl)], ["up", m(p.up)]];
        fields(dl, [...numbers, ["error", m(p.error)], ["source", p.source],
          ["measured", p.measured], ["origin", p.reference]]);
        box.append(dl);
      } else box.append(elem("p", t("unavailable"), "sub"));
      $("axes").append(box);
    }
    set("note", t(row.state === "disabled" ? "revoked" :
      status === "separate" ? "caution" : status === "timeOnly" ? "different" : "snapshot"));
  }

  function timeline() {
    const start = Math.floor(index / pageSize) * pageSize;
    const end = Math.min(rows.length, start + pageSize);
    if (start !== page) {
      page = start;
      $("rows").replaceChildren();
      rows.slice(start, end).forEach((r, offset) => {
        const tr = elem("tr", "");
        const button = elem("button", r.line);
        label(button, t("event") + " " + r.line);
        for (const value of [button, r.received, chip(r.state), r.reason, chip(r.zState), r.zReason]) {
          const td = elem("td", "");
          td.append(typeof value === "object" ? value : String(value));
          tr.append(td);
        }
        tr.onclick = () => select(start + offset);
        $("rows").append(tr);
      });
      set("page", (start + 1) + "–" + end + " / " + rows.length);
      $("back").disabled = start === 0;
      $("forward").disabled = end === rows.length;
    }
    Array.from($("rows").children).forEach((tr, i) => {
      const active = i + start === index;
      tr.classList.toggle("active", active);
      tr.querySelector("button").setAttribute("aria-current", active);
    });
  }

  function draw() {
    if (!rows.length) return;
    hitXY = Charts.path($("path"), rows, layout, index);
    hitZ = Charts.height($("height"), rows, layout, index);
    $("noXY").hidden = !!hitXY;
    $("noZ").hidden = !!hitZ;
  }

  function reading(id, values, bound) {
    const box = $(id);
    box.replaceChildren();
    for (const [name, value] of values) {
      const node = elem("span", "");
      node.append(elem("small", name + " "), value);
      box.append(node);
    }
    if (bound != null) box.append(elem("small", "± " + m(bound)));
  }

  function update() {
    const row = rows[index], { frame, value, repeated } = layout.points[index];
    const p = row.xy;
    set("frame", frame ? "#" + rows[frame.start].line + " – #" + rows[frame.end].line : "—");
    reading("xyReading", [["E", m(p?.east)], ["N", m(p?.north)]], p?.error);
    reading("zReading", [[t(key), m(value)]], value === null ? null : row.z.error);
    if (repeated) $("zReading").append(elem("small", t("repeat")));
    set("noXY", t("gapXY") + " · " + row.reason);
    set("noZ", t("gapZ"));
    set("axis", t(layout.byTime ? "time" : "ordinal"));
    $("prev").disabled = index === 0;
    $("next").disabled = index === rows.length - 1;
    $("cursor").value = index;
    $("cursor").setAttribute("aria-valuetext", t("event") + " " + row.line + ", " + elapsed(row));
    set("count", (index + 1) + " / " + rows.length);
    set("elapsed", elapsed(row));
    inspect(row);
    timeline();
    draw();
    if (!play) {
      set("announce", [t("event"), row.line, row.reason, $("xyReading").textContent,
        $("zReading").textContent, $("sync").textContent].join(" · "));
    }
  }

  function playback(running) {
    clearInterval(play);
    play = null;
    if (running) {
      play = setInterval(() => {
        index++;
        if (index === rows.length - 1) playback(false);
        update();
      }, 650);
    }
    label($("play"), t(running ? "pause" : "play"));
    $("symbol").setAttribute("d", running ? "M6 5h3v14H6z M15 5h3v14h-3z" : "M7 4v16l12-8z");
  }

  function select(i) {
    if (!Number.isInteger(i) || i < 0 || i >= rows.length) return;
    playback(false);
    index = i;
    update();
  }

  function render() {
    playback(false);
    showIssue(issue);
    const empty = !rows.length;
    $("data").hidden = empty;
    $("blank").hidden = !empty;
    $("badge").hidden = empty;
    set("name", t(empty ? "emptyTitle" : demo ? "ramp" : computed === "xyz" ? "xyzExample" : "local"));
    set("badge", demo ? t("synthetic") : computed ? "Rust · WebAssembly" : "JSONL");
    set("meta", "");
    if (empty) return;
    layout = Replay.layout(rows, key);
    set("meta", [ko ? "이벤트 " + rows.length + "개" : rows.length + " " + t("total"), layout.byTime ? elapsed(rows.at(-1)) : t("order"),
      rows[0].mode, "hp-replay · schema 2"].join("   /   "));
    $("play").disabled = $("cursor").disabled = rows.length === 1;
    $("cursor").max = rows.length - 1;
    for (const id of ["up", "msl"]) $(id).setAttribute("aria-pressed", id === key);
    update();
  }

  function replace(events, sample = false, generated = false) {
    computed = generated;
    request++;
    issue = null;
    rows = events;
    demo = sample;
    page = -1;
    index = sample ? Math.floor(rows.length / 2) : 0;
    if (sample && !rows[index].sync && rows[index - 1]?.sync) index--;
    key = rows.some(r => r.z?.msl != null) ? "msl" : "up";
    if (!events.length) {
      layout = hitXY = hitZ = null;
      for (const id of ["timing", "xyz", "axes", "rows", "xyReading", "zReading", "selection", "sync",
        "frame", "count", "elapsed", "announce", "page", "note", "noXY"]) $(id).replaceChildren();
      for (const id of ["path", "height"]) $(id).width = 0;
      $("cursor").max = $("cursor").value = 0;
      $("cursor").removeAttribute("aria-valuetext");
    }
    render();
  }

  async function openFiles(files, options = null) {
    const id = ++request;
    playback(false);
    if (files.length !== 1) return showIssue(new Error("one"));
    const file = files[0];
    if (file.size > Replay.maxBytes) return showIssue(new Error("limit"));
    showIssue(new Error("loading"));
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (id !== request) return;
      const encoding = bytes[0] === 255 && bytes[1] === 254 ? "utf-16le" : "utf-8";
      const text = new TextDecoder(encoding, { fatal: true }).decode(bytes);
      if (options) {
        const stream = HPWeb.decisions(hpBinary, text, options.mode, options.speed);
        replace(Replay.parseRows(stream), false, true);
      } else replace(Replay.parse(text));
    } catch (e) {
      if (id === request) showIssue(["format", "empty", "limit", "input", "policy"].includes(e.message) ? e : new Error("read"));
    }
  }

  if (embedded) {
    $("web").hidden = false;
    $("open").querySelector("[data-t]").dataset.t = "loadOutput";
    $("tryXYZ").onclick = () => {
      $("mode").value = "0";
      $("speed").value = "0";
      try {
        replace(Replay.parseRows(HPWeb.decisions(hpBinary, hpExample)), false, "xyz");
        select(rows.length - 1);
      } catch {
        showIssue(new Error("read"));
      }
    };
    $("run").onclick = () => {
      if (!$("speed").checkValidity() || $("speed").value === "") return showIssue(new Error("policy"));
      $("sourceFile").click();
    };
    $("sourceFile").onchange = e => {
      const files = Array.from(e.target.files);
      e.target.value = "";
      if (files.length) openFiles(files, { mode: Number($("mode").value), speed: Number($("speed").value) });
    };
  }
  $("file").onchange = e => {
    const files = Array.from(e.target.files);
    e.target.value = "";
    if (files.length) openFiles(files);
  };
  $("open").onclick = () => $("file").click();
  $("clear").onclick = () => replace([]);
  $("demo").onclick = () => replace(Replay.parse(demoJSONL), true);
  $("ko").onclick = () => language(true);
  $("en").onclick = () => language(false);
  for (const id of ["msl", "up"]) $(id).onclick = () => { key = id; render(); };
  $("prev").onclick = () => select(index - 1);
  $("next").onclick = () => select(index + 1);
  $("cursor").oninput = e => select(Number(e.target.value));
  $("back").onclick = () => select(page - pageSize);
  $("forward").onclick = () => select(page + pageSize);
  $("path").onclick = e => select(hitXY?.(e.offsetX, e.offsetY));
  $("height").onclick = e => select(hitZ?.(e.offsetX));
  $("play").onclick = () => {
    if (index === rows.length - 1) select(0);
    playback(!play);
  };
  window.addEventListener("dragover", e => {
    e.preventDefault();
    if (e.dataTransfer.types.includes("Files")) $("drop").hidden = false;
  });
  window.addEventListener("dragleave", e => { if (!e.relatedTarget) $("drop").hidden = true; });
  window.addEventListener("drop", e => {
    e.preventDefault();
    $("drop").hidden = true;
    openFiles(e.dataTransfer.files);
  });
  window.addEventListener("resize", draw);
  language(false);
  $("demo").click();
})();
