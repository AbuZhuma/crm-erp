// Where the boxes and lines of a scheme go (docs/021): layers from left to right, an order
// inside each layer that crosses fewer lines, positions that keep boxes and labels apart.
// The classic layered way, small: no library, no DOM, so `node --test` checks it.
//
// Input: `nodes` ([{ id }], in the order to prefer), `edges` ([{ from, to }]), `size(node)`
// and `labelSize(edge)` ({ w, h } or null). Output: boxes by id, lines with their points,
// label places, the whole width and height. A line that closes a cycle (a step back to an
// earlier state) runs right to left, through its own places like any long line.

const MARGIN = 24;
const LABEL_PAD = 16;
const SWEEPS = 12;
const ALIGN_PASSES = 4;

/** Split text into lines no wider than `max`, by words; a long word stays whole. */
export function wrapText(text, max, measure) {
  const lines = [];
  let line = "";
  for (const word of String(text).split(/\s+/).filter(Boolean)) {
    const next = line ? `${line} ${word}` : word;
    if (line && measure(next) > max) {
      lines.push(line);
      line = word;
    } else line = next;
  }
  if (line) lines.push(line);
  return lines.length ? lines : [""];
}

/** Edges that close a cycle, found by a walk in the nodes' order: they are drawn back. */
function backEdges(ids, out) {
  const state = new Map();
  const back = new Set();
  const walk = (start) => {
    // Iterative, so a long chain does not overflow the stack.
    const stack = [[start, 0]];
    state.set(start, 1);
    while (stack.length) {
      const top = stack[stack.length - 1];
      const list = out.get(top[0]);
      if (top[1] >= list.length) {
        state.set(top[0], 2);
        stack.pop();
        continue;
      }
      const e = list[top[1]++];
      const s = state.get(e.to);
      if (s === 1) back.add(e);
      else if (!s) {
        state.set(e.to, 1);
        stack.push([e.to, 0]);
      }
    }
  };
  for (const id of ids) if (!state.has(id)) walk(id);
  return back;
}

/** Longest path from the sources: a node sits one layer right of its rightmost source. */
function layers(ids, dag) {
  const indeg = new Map(ids.map((id) => [id, 0]));
  for (const e of dag) indeg.set(e.b, indeg.get(e.b) + 1);
  const layer = new Map(ids.map((id) => [id, 0]));
  const queue = ids.filter((id) => indeg.get(id) === 0);
  const outs = new Map(ids.map((id) => [id, []]));
  for (const e of dag) outs.get(e.a).push(e.b);
  for (let i = 0; i < queue.length; i++) {
    const v = queue[i];
    for (const w of outs.get(v)) {
      layer.set(w, Math.max(layer.get(w), layer.get(v) + 1));
      indeg.set(w, indeg.get(w) - 1);
      if (indeg.get(w) === 0) queue.push(w);
    }
  }
  return layer;
}

/** Crossings between two neighbouring layers, for the segments between them. */
function crossings(segs, pos) {
  let n = 0;
  for (let i = 0; i < segs.length; i++) {
    for (let j = i + 1; j < segs.length; j++) {
      const da = pos.get(segs[i][0]) - pos.get(segs[j][0]);
      const db = pos.get(segs[i][1]) - pos.get(segs[j][1]);
      if (da * db < 0) n++;
    }
  }
  return n;
}

/** Order inside layers: barycenters, down and up, keeping the best seen. */
function order(rows, segsBetween) {
  const pos = new Map();
  const index = () => rows.forEach((row) => row.forEach((v, i) => pos.set(v, i)));
  index();
  const total = () => segsBetween.reduce((n, segs) => n + crossings(segs, pos), 0);
  let best = rows.map((r) => [...r]);
  let bestN = total();
  const sortBy = (row, neighbours) => {
    const value = new Map(row.map((v) => {
      const ns = neighbours.get(v) ?? [];
      return [v, ns.length ? ns.reduce((s, u) => s + pos.get(u), 0) / ns.length : pos.get(v)];
    }));
    row.sort((x, y) => value.get(x) - value.get(y) || pos.get(x) - pos.get(y));
    row.forEach((v, i) => pos.set(v, i));
  };
  const left = new Map();
  const right = new Map();
  segsBetween.forEach((segs) => {
    for (const [a, b] of segs) {
      if (!left.has(b)) left.set(b, []);
      left.get(b).push(a);
      if (!right.has(a)) right.set(a, []);
      right.get(a).push(b);
    }
  });
  for (let sweep = 0; sweep < SWEEPS && bestN > 0; sweep++) {
    if (sweep % 2 === 0) for (let l = 1; l < rows.length; l++) sortBy(rows[l], left);
    else for (let l = rows.length - 2; l >= 0; l--) sortBy(rows[l], right);
    const n = total();
    if (n < bestN) {
      bestN = n;
      best = rows.map((r) => [...r]);
    }
  }
  return best;
}

/**
 * Tops of the boxes of one layer: as near to `want` as the order and gaps allow. Two
 * greedy passes, from the top and from the bottom, both keep the gaps; their mean does too.
 */
function place(want, heights, gap) {
  const n = want.length;
  const down = [];
  for (let i = 0; i < n; i++) down[i] = i ? Math.max(want[i], down[i - 1] + heights[i - 1] + gap) : want[i];
  const up = [];
  for (let i = n - 1; i >= 0; i--) up[i] = i < n - 1 ? Math.min(want[i], up[i + 1] - heights[i] - gap) : want[i];
  return down.map((d, i) => (d + up[i]) / 2);
}

export function layout({ nodes, edges, size, labelSize = () => null, gapX = 56, gapY = 28 }) {
  const ids = nodes.map((n) => n.id);
  const known = new Set(ids);
  const list = edges.filter((e) => known.has(e.from) && known.has(e.to) && e.from !== e.to);
  const out = new Map(ids.map((id) => [id, []]));
  for (const e of list) out.get(e.from).push(e);
  const back = backEdges(ids, out);
  // Each edge as it runs in the layering: a back edge turned around.
  const dag = list.map((e) => (back.has(e) ? { e, a: e.to, b: e.from } : { e, a: e.from, b: e.to }));
  const layer = layers(ids, dag);

  // Long edges pass through invisible points, one per layer they cross.
  const box = new Map();
  const nodeById = new Map(nodes.map((n) => [n.id, n]));
  for (const id of ids) box.set(id, { id, layer: layer.get(id), ...size(nodeById.get(id)), real: true });
  const chains = new Map();
  let dummy = 0;
  for (const d of dag) {
    const chain = [d.a];
    for (let l = layer.get(d.a) + 1; l < layer.get(d.b); l++) {
      const id = `\u0000${dummy++}`;
      box.set(id, { id, layer: l, w: 0, h: 8, real: false });
      chain.push(id);
    }
    chain.push(d.b);
    chains.set(d.e, chain);
  }
  const depth = Math.max(0, ...[...box.values()].map((b) => b.layer)) + 1;
  const rows = Array.from({ length: depth }, () => []);
  // The first order: the preferred one, points of long edges after their start.
  for (const id of ids) rows[layer.get(id)].push(id);
  for (const chain of chains.values()) for (const id of chain.slice(1, -1)) rows[box.get(id).layer].push(id);
  const segsBetween = Array.from({ length: Math.max(0, depth - 1) }, () => []);
  for (const chain of chains.values()) for (let i = 0; i + 1 < chain.length; i++) segsBetween[box.get(chain[i]).layer].push([chain[i], chain[i + 1]]);
  const ordered = order(rows, segsBetween);

  // Each line in the order it is drawn: a back edge from its source, against the layers.
  const drawn = new Map(dag.map((d) => [d.e, back.has(d.e) ? [...chains.get(d.e)].reverse() : chains.get(d.e)]));
  const labelGap = (e) => Math.min(box.get(drawn.get(e)[0]).layer, box.get(drawn.get(e)[1]).layer);

  // Columns: as wide as their widest box; gaps as wide as the labels that sit in them.
  const labels = new Map(list.map((e) => [e, labelSize(e)]));
  const colW = ordered.map((row) => Math.max(0, ...row.map((id) => box.get(id).w)));
  const gapW = segsBetween.map(() => gapX);
  for (const e of list) {
    const l = labels.get(e);
    if (l) gapW[labelGap(e)] = Math.max(gapW[labelGap(e)], l.w + 2 * LABEL_PAD);
  }
  const colX = [];
  let x = MARGIN;
  for (let l = 0; l < depth; l++) {
    colX[l] = x;
    x += colW[l] + (gapW[l] ?? 0);
  }
  for (const [l, row] of ordered.entries()) for (const id of row) {
    const b = box.get(id);
    b.x = colX[l] + (colW[l] - b.w) / 2;
  }

  // Rows: stacked first, then pulled toward the boxes they are tied to.
  for (const row of ordered) {
    let y = 0;
    for (const id of row) {
      box.get(id).y = y;
      y += box.get(id).h + gapY;
    }
  }
  const ties = new Map([...box.keys()].map((id) => [id, []]));
  for (const segs of segsBetween) for (const [a, b] of segs) {
    ties.get(a).push(b);
    ties.get(b).push(a);
  }
  const mid = (id) => box.get(id).y + box.get(id).h / 2;
  for (let pass = 0; pass < ALIGN_PASSES; pass++) {
    const seq = pass % 2 === 0 ? ordered : [...ordered].reverse();
    for (const row of seq) {
      const want = row.map((id) => {
        const ts = ties.get(id);
        const centre = ts.length ? ts.reduce((s, t) => s + mid(t), 0) / ts.length : mid(id);
        return centre - box.get(id).h / 2;
      });
      const tops = place(want, row.map((id) => box.get(id).h), gapY);
      row.forEach((id, i) => (box.get(id).y = tops[i]));
    }
  }
  const top = Math.min(...[...box.values()].map((b) => b.y));
  for (const b of box.values()) b.y += MARGIN - top;

  // Lines: straight inside a column, a curve across each gap. Points alternate: start,
  // then for each gap the place it leaves a column and the place it enters the next, end.
  const side = (b, right) => (right ? colX[b.layer] + colW[b.layer] : colX[b.layer]);
  const result = list.map((e) => {
    const chain = drawn.get(e).map((id) => box.get(id));
    const dir = chain[1].layer > chain[0].layer;
    const first = chain[0];
    const last = chain[chain.length - 1];
    const points = [{ x: dir ? first.x + first.w : first.x, y: first.y + first.h / 2 }];
    for (let i = 0; i + 1 < chain.length; i++) {
      points.push({ x: side(chain[i], dir), y: chain[i].y + chain[i].h / 2 });
      points.push({ x: side(chain[i + 1], !dir), y: chain[i + 1].y + chain[i + 1].h / 2 });
    }
    points.push({ x: dir ? last.x : last.x + last.w, y: last.y + last.h / 2 });
    const l = labels.get(e);
    const [p, q] = [points[1], points[2]];
    const label = l && { ...l, x: (p.x + q.x) / 2 - l.w / 2, y: (p.y + q.y) / 2 - l.h / 2 };
    // Where each curve crosses the middle of its gap: labels keep off these places.
    const ids = drawn.get(e);
    const curves = ids.slice(1).map((id, i) => ({ gap: Math.min(box.get(ids[i]).layer, box.get(id).layer), y: (points[2 * i + 1].y + points[2 * i + 2].y) / 2 }));
    return { edge: e, back: back.has(e), points, label, gap: labelGap(e), curves };
  });
  spreadLabels(result);
  const placed = new Map(ids.map((id) => [id, box.get(id)]));
  const all = [...placed.values(), ...result.filter((r) => r.label).map((r) => r.label)];
  return {
    nodes: placed,
    edges: result,
    width: Math.max(0, ...all.map((b) => b.x + b.w)) + MARGIN,
    height: Math.max(0, ...all.map((b) => b.y + b.h)) + MARGIN,
  };
}

/**
 * Labels sit in the middle of their gap, where every line of the gap crosses too. A label
 * that would cover another line or another label moves up or down, as little as it can.
 */
function spreadLabels(lines) {
  const byGap = new Map();
  for (const r of lines) {
    for (const [i, c] of r.curves.entries()) {
      if (!byGap.has(c.gap)) byGap.set(c.gap, { labels: [], crossings: [] });
      // A label's own line runs through it; it counts for the others only.
      byGap.get(c.gap).crossings.push({ y: c.y, owner: i === 0 ? r : null });
    }
    if (r.label) {
      if (!byGap.has(r.gap)) byGap.set(r.gap, { labels: [], crossings: [] });
      byGap.get(r.gap).labels.push(r);
    }
  }
  for (const { labels, crossings } of byGap.values()) {
    const placed = [];
    for (const r of labels.sort((a, b) => a.label.y - b.label.y)) {
      const l = r.label;
      const lines = crossings.filter((c) => c.owner !== r).map((c) => ({ top: c.y - 3, bottom: c.y + 3 }));
      const taken = [...lines, ...placed.map((p) => ({ top: p.y - 2, bottom: p.y + p.h + 2 }))];
      const free = (y) => taken.every((b) => y + l.h <= b.top || y >= b.bottom);
      const tries = [l.y, ...taken.flatMap((b) => [b.bottom, b.top - l.h])].filter(free);
      if (tries.length) l.y = tries.reduce((best, y) => (Math.abs(y - l.y) < Math.abs(best - l.y) ? y : best));
      placed.push(l);
    }
  }
}
