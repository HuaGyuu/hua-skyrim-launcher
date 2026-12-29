<script lang="ts">
  import type { DailyPoint } from "../playStats";
  import { formatDateKeyLong, formatDateKeyShort, formatDuration, formatWeekday } from "../format";
  import { t } from "../i18n.svelte";

  type Props = { points: DailyPoint[] };
  let { points }: Props = $props();

  const W = 1000;
  const H = 260;
  const PAD_L = 72;
  const PAD_R = 16;
  const PAD_T = 16;
  const PAD_B = 30;
  const plotW = W - PAD_L - PAD_R;
  const plotH = H - PAD_T - PAD_B;
  const rainbow = ["#ff5c5c", "#ff9f43", "#ffd93d", "#34d399", "#38bdf8", "#818cf8", "#e879f9"];

  let hovered = $state<number | null>(null);

  function niceMax(value: number): number {
    if (!Number.isFinite(value) || value <= 0) return 1;
    const exponent = Math.floor(Math.log10(value));
    const fraction = value / 10 ** exponent;
    const steps = [1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10];
    const nice = steps.find((step) => fraction <= step) ?? 10;
    return nice * 10 ** exponent;
  }

  const topMs = $derived(niceMax(Math.max(1, ...points.map((point) => point.durationMs))));
  const plotted = $derived(
    points.map((point, index) => ({
      ...point,
      x: points.length === 1 ? PAD_L + plotW / 2 : PAD_L + (index / (points.length - 1)) * plotW,
      y: PAD_T + plotH * (1 - point.durationMs / topMs)
    }))
  );
  const linePath = $derived(
    plotted
      .map((point, index) => `${index === 0 ? "M" : "L"}${point.x.toFixed(1)} ${point.y.toFixed(1)}`)
      .join(" ")
  );
  const areaPath = $derived(
    plotted.length > 0
      ? `${linePath} L${plotted[plotted.length - 1].x.toFixed(1)} ${PAD_T + plotH} L${plotted[0].x.toFixed(1)} ${PAD_T + plotH} Z`
      : ""
  );
  const labelIndices = $derived.by(() => {
    const count = points.length;
    if (count === 0) return [] as number[];
    if (count <= 7) return points.map((_, index) => index);
    const step = Math.ceil((count - 1) / 6);
    const indices: number[] = [];
    for (let index = 0; index < count; index += step) indices.push(index);
    if (indices[indices.length - 1] !== count - 1) indices.push(count - 1);
    return indices;
  });
  const hitWidth = $derived(points.length <= 1 ? plotW : plotW / (points.length - 1));
  const gridLines = $derived(
    [0, 0.25, 0.5, 0.75, 1].map((ratio) => ({
      ratio,
      y: PAD_T + plotH * (1 - ratio),
      label: ratio === 0 ? "0" : formatDuration(Math.round(topMs * ratio))
    }))
  );
  const hoveredPoint = $derived(hovered !== null ? (plotted[hovered] ?? null) : null);
</script>

<div class="play-chart">
  {#if points.length === 0}
    <div class="chart-empty">{t("还没有可展示的每日游玩记录")}</div>
  {:else}
    <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t("每日游玩时长折线图")}>
      <defs>
        <linearGradient id="play-chart-area" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#ff5c5c" stop-opacity="0.3" />
          <stop offset="20%" stop-color="#ff9f43" stop-opacity="0.26" />
          <stop offset="40%" stop-color="#ffd93d" stop-opacity="0.22" />
          <stop offset="60%" stop-color="#34d399" stop-opacity="0.22" />
          <stop offset="80%" stop-color="#38bdf8" stop-opacity="0.24" />
          <stop offset="100%" stop-color="#e879f9" stop-opacity="0.26" />
        </linearGradient>
        <linearGradient id="play-chart-line" x1="0%" y1="0%" x2="100%" y2="0%">
          {#each rainbow as color, index (color)}
            <stop offset={`${(index / (rainbow.length - 1)) * 100}%`} stop-color={color} />
          {/each}
        </linearGradient>
      </defs>
      {#each gridLines as line (line.ratio)}
        <line class="chart-grid" x1={PAD_L} x2={W - PAD_R} y1={line.y} y2={line.y} />
        <text class="chart-axis" x={PAD_L - 10} y={line.y + 4} text-anchor="end">{line.label}</text>
      {/each}
      <path class="chart-area" d={areaPath} />
      <path class="chart-glow" d={linePath} />
      <path class="chart-line" d={linePath} />
      {#if hoveredPoint}
        <line
          class="chart-guide"
          x1={hoveredPoint.x}
          x2={hoveredPoint.x}
          y1={PAD_T}
          y2={PAD_T + plotH}
        />
      {/if}
      {#each labelIndices as index (index)}
        <text class="chart-axis" x={plotted[index].x} y={H - 6} text-anchor="middle">
          {formatDateKeyShort(points[index].date)}
        </text>
      {/each}
      {#each plotted as point, index (point.date)}
        <g
          class={`chart-dot${hovered === index ? " active" : ""}`}
          style={`--dot-color: ${rainbow[index % rainbow.length]};`}
        >
          <circle cx={point.x} cy={point.y} r={hovered === index ? 5.5 : 3.5} />
        </g>
        <rect
          class="chart-hit"
          role="button"
          tabindex="0"
          aria-label={`${formatDateKeyLong(point.date)} ${formatDuration(point.durationMs)}`}
          x={Math.max(PAD_L, point.x - hitWidth / 2)}
          y={PAD_T}
          width={hitWidth}
          height={plotH}
          onmouseenter={() => (hovered = index)}
          onmouseleave={() => (hovered = null)}
          onfocus={() => (hovered = index)}
          onblur={() => (hovered = null)}
        />
      {/each}
    </svg>
    {#if hoveredPoint}
      <div
        class="chart-tooltip"
        style={`left: ${Math.min(86, Math.max(14, (hoveredPoint.x / W) * 100))}%; top: ${(hoveredPoint.y / H) * 100}%;`}
      >
        <span class="chart-tooltip-date">{formatDateKeyLong(hoveredPoint.date)} · {formatWeekday(hoveredPoint.date)}</span>
        <strong>{formatDuration(hoveredPoint.durationMs)}</strong>
        <small>{t("{0} 次游玩", [hoveredPoint.sessionCount])}</small>
      </div>
    {/if}
  {/if}
</div>

<style>
  .play-chart {
    position: relative;
    width: 100%;
  }

  .play-chart svg {
    display: block;
    width: 100%;
    height: auto;
    overflow: visible;
  }

  .chart-grid {
    stroke: var(--border);
    stroke-width: 1;
    stroke-dasharray: 3 5;
  }

  .chart-axis {
    fill: var(--muted-2);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }

  .chart-area {
    fill: url(#play-chart-area);
  }

  .chart-glow {
    fill: none;
    stroke: url(#play-chart-line);
    stroke-width: 9;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0.18;
  }

  .chart-line {
    fill: none;
    stroke: url(#play-chart-line);
    stroke-width: 2.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .chart-guide {
    stroke: rgba(var(--accent-rgb), 0.35);
    stroke-width: 1;
    stroke-dasharray: 2 4;
  }

  .chart-dot circle {
    fill: var(--surface-solid);
    stroke: var(--dot-color, var(--accent));
    stroke-width: 2;
    transition: r 0.12s ease;
  }

  .chart-dot.active circle {
    fill: var(--dot-color, var(--accent));
  }

  .chart-hit {
    fill: transparent;
    outline: none;
  }

  .chart-tooltip {
    position: absolute;
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 110px;
    padding: 8px 11px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-solid);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.28);
    text-align: center;
    white-space: nowrap;
    pointer-events: none;
    transform: translate(-50%, calc(-100% - 8px));
  }

  .chart-tooltip-date {
    color: var(--muted);
    font-size: 10.5px;
  }

  .chart-tooltip strong {
    color: var(--text);
    font-size: 13px;
    font-weight: 650;
  }

  .chart-tooltip small {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .chart-empty {
    display: grid;
    place-items: center;
    height: 160px;
    color: var(--muted);
    font-size: 12px;
  }
</style>
