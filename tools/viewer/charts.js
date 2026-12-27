"use strict";

// All coordinates below are CSS pixels. Resize the backing buffer separately for HiDPI.
const Charts = (() => {
  function setup(canvas) {
    const { width: w, height: h } = canvas.getBoundingClientRect();
    const ratio = Math.min(3, window.devicePixelRatio || 1);
    canvas.width = Math.round(w * ratio);
    canvas.height = Math.round(h * ratio);
    const c = canvas.getContext("2d");
    c.scale(ratio, ratio);
    c.font = "11px Consolas, monospace";
    c.textBaseline = "middle";
    c.lineCap = "round";
    c.lineJoin = "round";
    return { c, w, h };
  }

  function line(c, x, y, a, b, color, width = 1) {
    c.strokeStyle = color;
    c.lineWidth = width;
    c.beginPath();
    c.moveTo(x, y);
    c.lineTo(a, b);
    c.stroke();
  }

  function dot(c, x, y, radius, fill, stroke, width = 1) {
    c.beginPath();
    c.arc(x, y, radius, 0, 2 * Math.PI);
    c.fillStyle = fill;
    c.fill();
    if (stroke) {
      c.strokeStyle = stroke;
      c.lineWidth = width;
      c.stroke();
    }
  }

  function label(c, text, x, y, color, align = "center") {
    c.fillStyle = color;
    c.textAlign = align;
    c.fillText(text, x, y);
  }

  function tick(n) {
    return Math.abs(n) >= 10000 ? n.toExponential(1) : String(+n.toFixed(2));
  }

  function path(canvas, rows, layout, index) {
    const { c, w, h } = setup(canvas);
    const frame = layout.points[index].frame;
    if (!frame || w < 110 || h < 100) return null;
    const { start, end } = frame;
    let left = Infinity, right = -Infinity, low = Infinity, high = -Infinity;
    for (let i = start; i <= end; i++) {
      const p = rows[i].xy;
      left = Math.min(p.east, left);
      right = Math.max(p.east, right);
      low = Math.min(p.north, low);
      high = Math.max(p.north, high);
    }
    const scale = Math.min((w - 100) / Math.max(4, right - left), (h - 62) / Math.max(4, high - low));
    const x = east => (east - (right + left) / 2) * scale + (w + 32) / 2;
    const y = north => (h - 18) / 2 - (north - (high + low) / 2) * scale;
    const unit = 10 ** Math.floor(Math.log10(45 / scale));
    const step = [1, 2, 5, 10].find(n => n * unit * scale >= 45) * unit;
    const grid = "#284651", text = "#a2bec6";
    const x0 = Math.round((right + left) / 2 / step);
    const y0 = Math.round((high + low) / 2 / step);
    const count = Math.ceil(Math.max(w, h) / (step * scale));
    for (let k = -count; k <= count; k++) {
      const east = (x0 + k) * step, north = (y0 + k) * step;
      if (x(east) >= 36 && x(east) < w - 14) {
        line(c, x(east), 4, x(east), h - 23, east === 0 ? "#44646c" : grid);
        label(c, tick(east), x(east), h - 8, text);
      }
      if (y(north) >= 7 && y(north) < h - 23) {
        line(c, 36, y(north), w - 4, y(north), north === 0 ? "#44646c" : grid);
        label(c, tick(north), 30, y(north), text, "right");
      }
    }
    const p = rows[index].xy, px = x(p.east), py = y(p.north);
    const radius = p.error * scale;
    if (radius > 0) {
      c.save();
      c.beginPath();
      c.rect(36, 0, w - 36, h - 22);
      c.clip();
      c.setLineDash([4, 4]);
      dot(c, px, py, Math.min(radius, w + h), "#68e6cd20", "#78ead2a0");
      c.restore();
    }
    const hits = [];
    c.beginPath();
    for (let i = start; i <= end; i++) {
      const q = rows[i].xy;
      const a = x(q.east), b = y(q.north);
      c.lineTo(a, b);
      hits.push({ x: a, y: b, i });
    }
    c.lineWidth = 3;
    c.strokeStyle = "#68e6cd";
    c.stroke();
    for (const hit of hits) {
      if (hit.i === start || hit.i === end || (end - start < 300 && rows[hit.i - 1].xy.measured !== rows[hit.i].xy.measured)) {
        dot(c, hit.x, hit.y, 3.5, "#112e38", "#68e6cd", 2);
      }
    }
    dot(c, px, py, 12, "#68e6cd40");
    dot(c, px, py, 6, "#21bfa3", "white", 2.5);
    label(c, "N", w - 12, 9, "#dfefef");
    line(c, w - 12, 18, w - 12, 34, text, 1.5);
    line(c, w - 12, 18, w - 17, 24, text, 1.5);
    line(c, w - 12, 18, w - 7, 24, text, 1.5);
    return (a, b) => {
      let best = 16;
      let result;
      for (const hit of hits) {
        const distance = Math.hypot(a - hit.x, b - hit.y);
        if (distance < best) {
          best = distance;
          result = hit.i;
        }
      }
      return result;
    };
  }

  function height(canvas, rows, layout, index) {
    const { c, w, h } = setup(canvas);
    const { points, duration, byTime } = layout;
    let low = Infinity, high = -Infinity;
    for (const p of points) {
      if (p.value === null) continue;
      low = Math.min(low, p.value);
      high = Math.max(high, p.value);
    }
    if (low === Infinity || w < 110 || h < 100) return null;
    const left = 53, right = w - 21, bottom = h - 26;
    const x = i => left + points[i].x * (right - left);
    const mid = (low + high) / 2, span = Math.max(1, (high - low) * 1.25);
    const y = value => (bottom + 10) / 2 - (value - mid) / span * (bottom - 10);
    const last = points.length - 1;
    const orange = "#bc4d12", text = "#556972";

    c.fillStyle = "#e6ecec";
    for (let i = 0; i <= last; i++) {
      if (points[i].value !== null) continue;
      const a = i ? (x(i - 1) + x(i)) / 2 : left;
      const b = i < last ? (x(i) + x(i + 1)) / 2 : right;
      c.fillRect(a, 10, Math.max(2, b - a), bottom - 10);
    }
    for (let j = -2; j <= 2; j++) {
      const n = mid + j * span / 4;
      line(c, left, y(n), right, y(n), "#d9e2e2");
      label(c, tick(n), left - 9, y(n), text, "right");
    }
    const ticks = Math.min(last, Math.max(1, Math.floor((right - left) / 75)));
    for (let i = 0; i <= ticks; i++) {
      const f = ticks ? i / ticks : 0.5;
      const j = Math.round(last * f);
      const secs = Number(duration) * f / 1000;
      const value = byTime ? (duration < 100n ? secs.toFixed(3) : tick(secs)) : "#" + (j + 1);
      label(c, value, byTime ? left + (right - left) * f : x(j), h - 9, text);
    }

    c.beginPath();
    points.forEach((p, i) => {
      if (p.value === null) return;
      if (p.join) c.lineTo(x(i), y(p.value));
      else c.moveTo(x(i), y(p.value));
    });
    c.strokeStyle = orange;
    c.lineWidth = 2.5;
    c.stroke();
    points.forEach((p, i) => {
      if (p.value === null || (last > 350 && p.join && points[i + 1]?.join)) return;
      dot(c, x(i), y(p.value), 3.2, p.repeated ? "white" : orange, p.repeated ? orange : "white", 1.4);
    });
    c.setLineDash([4, 4]);
    line(c, x(index), 4, x(index), bottom, "#2a414a", 1.5);
    c.setLineDash([]);
    const selected = points[index];
    if (selected.value !== null) {
      const pos = y(selected.value);
      const error = rows[index].z.error;
      if (error !== null && error > 0) {
        line(c, x(index), Math.max(5, y(selected.value + error)), x(index),
          Math.min(bottom, y(selected.value - error)), "#bf501749", 9);
      }
      dot(c, x(index), pos, 10, "#bc4d1229");
      dot(c, x(index), pos, 5.5, selected.repeated ? "white" : orange, selected.repeated ? orange : "white", 2);
    }
    return a => {
      let nearest = 0;
      for (let i = 1; i <= last; i++) {
        if (Math.abs(a - x(i)) < Math.abs(a - x(nearest))) nearest = i;
      }
      return nearest;
    };
  }

  return { path, height };
})();
