<script lang="ts">
  import { t } from "../i18n.svelte";
  import { launchFx } from "../launchFx.svelte";
  import { theme } from "../theme.svelte";
  import Icon from "./Icon.svelte";
  import RuneArt from "./RuneArt.svelte";

  const STAGE_KEYS = [
    "校验游戏本体与插件…",
    "装载 Mod 与排序…",
    "通过 SKSE 唤醒天际…"
  ] as const;

  function seeded(index: number, salt: number): number {
    const value = Math.sin(index * 12.9898 + salt * 78.233) * 43758.5453;
    return value - Math.floor(value);
  }

  const particles = Array.from({ length: 38 }, (_, index) => {
    const ember = index >= 26;
    return {
      ember,
      x: ember ? 30 + seeded(index, 1) * 40 : seeded(index, 2) * 100,
      y: ember ? 78 + seeded(index, 3) * 18 : seeded(index, 4) * 100,
      size: ember ? 2 + seeded(index, 5) * 2.4 : 1 + seeded(index, 6) * 2.2,
      delay: seeded(index, 7) * 5.2,
      duration: ember ? 3.8 + seeded(index, 8) * 3.4 : 6.4 + seeded(index, 9) * 6,
      opacity: ember ? 0.5 + seeded(index, 10) * 0.45 : 0.2 + seeded(index, 11) * 0.42
    };
  });

  const ticks = Array.from({ length: 24 }, (_, index) => index * 15);

  function rgbTuple(hex: string): [number, number, number] {
    const normalized = hex.trim().replace(/^#/, "");
    const value =
      normalized.length === 3
        ? normalized
            .split("")
            .map((part) => part + part)
            .join("")
        : normalized;
    const parsed = Number.parseInt(value, 16);
    if (!Number.isFinite(parsed)) return [127, 215, 240];
    return [(parsed >> 16) & 255, (parsed >> 8) & 255, parsed & 255];
  }

  function mixHex(source: string, target: string, weight: number): string {
    const from = rgbTuple(source);
    const to = rgbTuple(target);
    const mix = (a: number, b: number) => Math.round(a * (1 - weight) + b * weight);
    return `#${[mix(from[0], to[0]), mix(from[1], to[1]), mix(from[2], to[2])]
      .map((part) => part.toString(16).padStart(2, "0"))
      .join("")}`;
  }

  let stageIndex = $state(0);

  const styleClass = $derived(
    launchFx.style === "night" ? "style-night" : `style-theme mode-${theme.mode}`
  );
  const isLightTheme = $derived(launchFx.style === "theme" && theme.mode === "light");
  const strongColor = $derived(
    isLightTheme ? mixHex(launchFx.color, "#1b4f7d", 0.46) : launchFx.color
  );
  const strongRgb = $derived(rgbTuple(strongColor).join(", "));
  const stageTexts = $derived(STAGE_KEYS.map((key) => t(key)));

  $effect(() => {
    launchFx.runId;
    if (!launchFx.active || launchFx.phase !== "launching") return;
    stageIndex = 0;
    const timer = setInterval(() => {
      stageIndex = Math.min(stageIndex + 1, STAGE_KEYS.length - 1);
    }, 820);
    return () => clearInterval(timer);
  });
</script>

{#if launchFx.active}
  <div
    class={`launch-fx ${styleClass} phase-${launchFx.phase}${launchFx.failed ? " failed" : ""}`}
    style={`--fx:${launchFx.color}; --fx-rgb:${launchFx.rgb}; --fx-strong:${strongColor}; --fx-strong-rgb:${strongRgb};`}
    role="status"
    aria-live="polite"
    aria-label={launchFx.phase === "launching"
      ? `${t("正在启动")} ${launchFx.name}`
      : launchFx.failed
        ? t("启动未完成")
        : t("已启动，正在进入天际")}
  >
    <div class="lfx-backdrop" aria-hidden="true"></div>
    <div class="lfx-aurora lfx-aurora-a" aria-hidden="true"></div>
    <div class="lfx-aurora lfx-aurora-b" aria-hidden="true"></div>
    <div class="lfx-particles" aria-hidden="true">
      {#each particles as particle, index (index)}
        <span
          class={`lfx-particle${particle.ember ? " ember" : ""}`}
          style={`--x:${particle.x}%; --y:${particle.y}%; --size:${particle.size}px; --delay:${particle.delay}s; --duration:${particle.duration}s; --opacity:${particle.opacity};`}
        ></span>
      {/each}
    </div>
    <div class="lfx-vignette" aria-hidden="true"></div>

    <div class="lfx-stage">
      <div class="lfx-sigil-wrap">
        <div class="lfx-halo" aria-hidden="true"></div>
        <svg class="lfx-rings" viewBox="0 0 280 280" aria-hidden="true">
          <g class="lfx-ticks">
            {#each ticks as angle}
              <line
                x1="140"
                y1="8"
                x2="140"
                y2={angle % 45 === 0 ? 20 : 15}
                transform={`rotate(${angle} 140 140)`}
              />
            {/each}
          </g>
          <circle class="lfx-ring lfx-ring-outer" cx="140" cy="140" r="126" />
          <circle class="lfx-ring lfx-ring-dash" cx="140" cy="140" r="113" />
          <circle class="lfx-ring lfx-ring-arc" cx="140" cy="140" r="99" />
        </svg>
        <div class="lfx-sigil"><RuneArt size={184} /></div>
        <div class="lfx-flare" aria-hidden="true"></div>
      </div>

      <div class="lfx-copy">
        <div class="lfx-eyebrow">
          <span class="lfx-eyebrow-line" aria-hidden="true"></span>
          <span>AWAKENING</span>
          <span class="lfx-eyebrow-line" aria-hidden="true"></span>
        </div>
        <div class="lfx-name">{launchFx.name}</div>
        <div class="lfx-status">
          {#if launchFx.phase === "launching"}
            <span class="lfx-status-dot" aria-hidden="true"></span>
            <span>{stageTexts[stageIndex]}</span>
          {:else if launchFx.failed}
            <Icon name="alert" size={15} />
            <span>{t("启动未完成")}</span>
          {:else}
            <Icon name="check" size={15} />
            <span>{t("已启动，正在进入天际")}</span>
          {/if}
        </div>
        <div class="lfx-progress" aria-hidden="true"><span></span></div>
      </div>
    </div>

    {#if launchFx.previewing}
      <div class="lfx-preview-tag">{t("启动动画预览")}</div>
    {/if}
    <div class="lfx-foot" aria-hidden="true">SKYRIM SPECIAL EDITION</div>
  </div>
{/if}

<style>
  .launch-fx {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    overflow: hidden;
    isolation: isolate;
    user-select: none;
    transition: opacity 0.36s ease;
  }

  .launch-fx.phase-leaving {
    opacity: 0;
    pointer-events: none;
  }

  .lfx-backdrop,
  .lfx-vignette,
  .lfx-particles,
  .lfx-aurora {
    position: absolute;
    pointer-events: none;
  }

  .lfx-backdrop {
    inset: 0;
    z-index: -4;
    animation: lfx-fade-in 0.34s ease backwards;
  }

  .lfx-vignette {
    inset: 0;
    z-index: 2;
    background: radial-gradient(ellipse at 50% 46%, transparent 38%, rgba(0, 0, 0, 0.42) 100%);
  }

  .lfx-aurora {
    z-index: -3;
    border-radius: 50%;
    filter: blur(72px);
    mix-blend-mode: screen;
    will-change: transform, opacity;
  }

  .lfx-aurora-a {
    top: 50%;
    left: 50%;
    width: min(72vw, 880px);
    height: min(72vw, 880px);
    background: radial-gradient(circle, rgba(var(--fx-rgb), 0.5) 0%, transparent 66%);
    opacity: 0.5;
    animation: lfx-aurora-a 9s ease-in-out infinite alternate;
  }

  .lfx-aurora-b {
    right: -8%;
    bottom: -22%;
    width: min(56vw, 700px);
    height: min(56vw, 700px);
    background: radial-gradient(circle, rgba(48, 110, 220, 0.45) 0%, transparent 68%);
    opacity: 0.42;
    animation: lfx-aurora-b 11s ease-in-out infinite alternate;
  }

  .lfx-particles {
    inset: 0;
    z-index: -1;
    overflow: hidden;
  }

  .lfx-particle {
    position: absolute;
    top: var(--y);
    left: var(--x);
    width: var(--size);
    height: var(--size);
    border-radius: 50%;
    background: var(--fx-strong);
    box-shadow: 0 0 9px rgba(var(--fx-strong-rgb), 0.9);
    opacity: 0;
    animation: lfx-particle-drift var(--duration) ease-in-out var(--delay) infinite;
    will-change: transform, opacity;
  }

  .lfx-particle.ember {
    background: #fff5dd;
    box-shadow:
      0 0 10px rgba(var(--fx-rgb), 1),
      0 0 22px rgba(var(--fx-rgb), 0.65);
    animation-name: lfx-ember-rise;
  }

  .lfx-stage {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 0 24px;
    text-align: center;
    animation: lfx-stage-in 0.62s cubic-bezier(0.16, 1, 0.3, 1) backwards;
    transition:
      transform 0.36s var(--ease-out),
      opacity 0.36s ease;
  }

  .phase-leaving .lfx-stage {
    transform: scale(1.07);
    opacity: 0;
  }

  .lfx-sigil-wrap {
    position: relative;
    display: grid;
    place-items: center;
    width: 300px;
    height: 300px;
  }

  .lfx-halo {
    position: absolute;
    width: 260px;
    height: 260px;
    border-radius: 50%;
    background: radial-gradient(circle, rgba(var(--fx-strong-rgb), 0.34) 0%, rgba(var(--fx-strong-rgb), 0.12) 38%, transparent 70%);
    filter: blur(12px);
    animation: lfx-halo-breathe 2.8s ease-in-out infinite alternate;
    transition:
      transform 0.45s var(--ease-out),
      opacity 0.45s ease;
  }

  .lfx-rings {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
    color: var(--fx-strong);
  }

  .lfx-ring {
    fill: none;
    stroke: currentColor;
    transform-box: fill-box;
    transform-origin: center;
  }

  .lfx-ring-outer {
    stroke-width: 1.2;
    stroke-opacity: 0.32;
    stroke-dasharray: 2 6;
    animation: lfx-spin 34s linear infinite;
  }

  .lfx-ring-dash {
    stroke-width: 1.6;
    stroke-opacity: 0.52;
    stroke-dasharray: 86 16 28 16;
    animation: lfx-spin 18s linear infinite reverse;
  }

  .lfx-ring-arc {
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-opacity: 0.95;
    stroke-dasharray: 280 380;
    stroke-dashoffset: 280;
    animation:
      lfx-arc-draw 1.15s cubic-bezier(0.2, 0.8, 0.2, 1) 0.08s forwards,
      lfx-spin 8s linear 1.25s infinite;
    filter: drop-shadow(0 0 6px rgba(var(--fx-strong-rgb), 0.7));
  }

  .lfx-ticks {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.1;
    stroke-opacity: 0.38;
    transform-box: fill-box;
    transform-origin: center;
    animation: lfx-spin 46s linear infinite reverse;
  }

  .lfx-sigil {
    position: relative;
    display: grid;
    place-items: center;
    color: var(--fx-strong);
    filter: drop-shadow(0 0 18px rgba(var(--fx-strong-rgb), 0.55));
    animation: lfx-sigil-in 0.85s cubic-bezier(0.16, 1, 0.3, 1) backwards;
    transition:
      transform 0.5s var(--ease-out),
      filter 0.5s ease;
  }

  .lfx-flare {
    position: absolute;
    width: 340px;
    height: 340px;
    border-radius: 50%;
    background: radial-gradient(circle, rgba(255, 255, 255, 0.95) 0%, rgba(var(--fx-rgb), 0.75) 24%, transparent 66%);
    opacity: 0;
    transform: scale(0.35);
    pointer-events: none;
  }

  .phase-success .lfx-sigil,
  .phase-leaving:not(.failed) .lfx-sigil {
    transform: scale(1.07);
    filter:
      drop-shadow(0 0 26px rgba(var(--fx-strong-rgb), 0.85))
      brightness(1.18);
  }

  .phase-success .lfx-halo,
  .phase-leaving:not(.failed) .lfx-halo {
    transform: scale(1.28);
    opacity: 1;
  }

  .phase-success .lfx-flare {
    animation: lfx-flare 0.62s ease-out forwards;
  }

  .phase-success .lfx-ring-arc {
    stroke-opacity: 1;
  }

  .lfx-copy {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    margin-top: 2px;
  }

  .lfx-eyebrow {
    display: flex;
    align-items: center;
    gap: 13px;
    color: var(--fx-strong);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.42em;
    text-indent: 0.42em;
    text-transform: uppercase;
  }

  .lfx-eyebrow-line {
    width: 34px;
    height: 1px;
    background: linear-gradient(90deg, transparent, rgba(var(--fx-strong-rgb), 0.7));
  }

  .lfx-eyebrow-line:last-child {
    transform: scaleX(-1);
  }

  .lfx-name {
    max-width: min(76vw, 760px);
    overflow: hidden;
    color: var(--fx-ink);
    font-size: clamp(28px, 4.2vw, 42px);
    font-weight: 700;
    letter-spacing: 0.04em;
    line-height: 1.25;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-shadow: 0 2px 24px rgba(var(--fx-strong-rgb), 0.24);
  }

  .lfx-status {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 24px;
    color: var(--fx-muted);
    font-size: 13px;
    letter-spacing: 0.06em;
  }

  .phase-success .lfx-status,
  .phase-leaving:not(.failed) .lfx-status {
    color: var(--fx-strong);
  }

  .failed .lfx-status {
    color: var(--fx-muted);
  }

  .lfx-status-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--fx-strong);
    box-shadow: 0 0 10px rgba(var(--fx-strong-rgb), 0.95);
    animation: lfx-dot-pulse 1.15s ease-in-out infinite;
  }

  .lfx-progress {
    position: relative;
    width: 190px;
    height: 2px;
    margin-top: 6px;
    overflow: hidden;
    border-radius: 99px;
    background: var(--fx-line);
  }

  .lfx-progress span {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    width: 38%;
    border-radius: inherit;
    background: linear-gradient(90deg, transparent, var(--fx-strong), transparent);
    animation: lfx-progress-sweep 1.35s ease-in-out infinite;
  }

  .phase-success .lfx-progress span,
  .phase-leaving:not(.failed) .lfx-progress span {
    width: 100%;
    background: var(--fx-strong);
    animation: none;
    transition: width 0.32s ease;
  }

  .lfx-preview-tag {
    position: absolute;
    top: 22px;
    left: 50%;
    z-index: 3;
    transform: translateX(-50%);
    padding: 5px 13px;
    border: 1px solid var(--fx-line);
    border-radius: 99px;
    background: rgba(0, 0, 0, 0.16);
    color: var(--fx-muted);
    font-size: 11px;
    letter-spacing: 0.08em;
    white-space: nowrap;
  }

  .lfx-foot {
    position: absolute;
    bottom: 24px;
    left: 50%;
    z-index: 3;
    transform: translateX(-50%);
    color: var(--fx-muted);
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: 0.46em;
    text-indent: 0.46em;
    white-space: nowrap;
    opacity: 0.66;
  }

  /* Night veil: always dark, independent of the app theme. */
  .launch-fx.style-night,
  .launch-fx.style-theme.mode-dark {
    --fx-ink: #f3f8ff;
    --fx-muted: rgba(211, 228, 255, 0.72);
    --fx-line: rgba(255, 255, 255, 0.13);
    color: var(--fx-ink);
    background: #050912;
  }

  .style-night .lfx-backdrop,
  .style-theme.mode-dark .lfx-backdrop {
    background:
      radial-gradient(ellipse 62% 52% at 50% 43%, rgba(var(--fx-rgb), 0.24), transparent 70%),
      radial-gradient(ellipse 52% 46% at 10% 96%, rgba(35, 86, 190, 0.32), transparent 72%),
      linear-gradient(158deg, #070d1a 0%, #040811 54%, #060b15 100%);
  }

  .style-night .lfx-preview-tag,
  .style-theme.mode-dark .lfx-preview-tag {
    background: rgba(255, 255, 255, 0.06);
  }

  /* Theme-following veil: bright clear-sky curtain in light mode. */
  .launch-fx.style-theme.mode-light {
    --fx-ink: #13233a;
    --fx-muted: #4c607c;
    --fx-line: rgba(21, 52, 92, 0.16);
    color: var(--fx-ink);
    background: #eef3fb;
  }

  .style-theme.mode-light .lfx-backdrop {
    background:
      radial-gradient(ellipse 62% 52% at 50% 42%, rgba(var(--fx-strong-rgb), 0.24), transparent 70%),
      radial-gradient(ellipse 55% 48% at 86% 94%, rgba(255, 255, 255, 0.95), transparent 72%),
      linear-gradient(158deg, #fbfdff 0%, #e9f2fe 50%, #edf4fd 100%);
  }

  .style-theme.mode-light .lfx-vignette {
    background: radial-gradient(ellipse at 50% 46%, transparent 44%, rgba(30, 68, 118, 0.1) 100%);
  }

  .style-theme.mode-light .lfx-aurora {
    mix-blend-mode: normal;
    opacity: 0.42;
  }

  .style-theme.mode-light .lfx-aurora-b {
    background: radial-gradient(circle, rgba(255, 255, 255, 0.95) 0%, transparent 68%);
    opacity: 0.7;
  }

  .style-theme.mode-light .lfx-particle {
    box-shadow: 0 0 8px rgba(var(--fx-strong-rgb), 0.5);
  }

  .style-theme.mode-light .lfx-particle.ember {
    background: #ffffff;
    box-shadow:
      0 0 8px rgba(var(--fx-strong-rgb), 0.6),
      0 0 18px rgba(var(--fx-strong-rgb), 0.35);
  }

  .style-theme.mode-light .lfx-halo {
    background: radial-gradient(circle, rgba(var(--fx-strong-rgb), 0.28) 0%, rgba(var(--fx-strong-rgb), 0.09) 38%, transparent 70%);
  }

  .style-theme.mode-light .lfx-flare {
    background: radial-gradient(circle, rgba(255, 255, 255, 0.98) 0%, rgba(var(--fx-strong-rgb), 0.6) 24%, transparent 66%);
  }

  .style-theme.mode-light .lfx-preview-tag {
    background: rgba(255, 255, 255, 0.58);
  }

  .style-theme.mode-light .lfx-name {
    text-shadow: 0 2px 20px rgba(255, 255, 255, 0.8);
  }

  @keyframes lfx-fade-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes lfx-stage-in {
    from {
      opacity: 0;
      transform: translateY(14px) scale(0.94);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  @keyframes lfx-sigil-in {
    from {
      opacity: 0;
      transform: scale(0.62) rotate(-16deg);
    }
    to {
      opacity: 1;
      transform: scale(1) rotate(0deg);
    }
  }

  @keyframes lfx-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @keyframes lfx-arc-draw {
    to {
      stroke-dashoffset: 0;
    }
  }

  @keyframes lfx-halo-breathe {
    from {
      opacity: 0.72;
      transform: scale(0.94);
    }
    to {
      opacity: 1;
      transform: scale(1.06);
    }
  }

  @keyframes lfx-aurora-a {
    from {
      transform: translate(-50%, -50%) scale(0.9);
    }
    to {
      transform: translate(-46%, -54%) scale(1.12);
    }
  }

  @keyframes lfx-aurora-b {
    from {
      transform: translate(0, 0) scale(0.92);
    }
    to {
      transform: translate(-8%, -8%) scale(1.08);
    }
  }

  @keyframes lfx-particle-drift {
    0%,
    100% {
      opacity: 0;
      transform: translate3d(0, 10px, 0) scale(0.65);
    }
    18% {
      opacity: var(--opacity);
    }
    50% {
      opacity: var(--opacity);
      transform: translate3d(12px, -18px, 0) scale(1.08);
    }
    82% {
      opacity: var(--opacity);
    }
    100% {
      transform: translate3d(-6px, -38px, 0) scale(0.75);
    }
  }

  @keyframes lfx-ember-rise {
    0% {
      opacity: 0;
      transform: translate3d(0, 24px, 0) scale(0.45);
    }
    12% {
      opacity: var(--opacity);
    }
    72% {
      opacity: var(--opacity);
    }
    100% {
      opacity: 0;
      transform: translate3d(-26px, -200px, 0) scale(0.2);
    }
  }

  @keyframes lfx-progress-sweep {
    from {
      transform: translateX(-120%);
    }
    to {
      transform: translateX(365%);
    }
  }

  @keyframes lfx-dot-pulse {
    0%,
    100% {
      opacity: 0.35;
      transform: scale(0.8);
    }
    50% {
      opacity: 1;
      transform: scale(1.15);
    }
  }

  @keyframes lfx-flare {
    0% {
      opacity: 0;
      transform: scale(0.3);
    }
    28% {
      opacity: 0.95;
    }
    100% {
      opacity: 0;
      transform: scale(1.35);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .launch-fx *,
    .launch-fx *::before,
    .launch-fx *::after {
      animation-duration: 0.001ms !important;
      animation-iteration-count: 1 !important;
      transition-duration: 0.001ms !important;
    }
  }
</style>
