<script lang="ts">
  type Props = {
    name: string;
    size?: number;
    stroke?: number;
    className?: string;
  };
  let { name = "circle", size = 20, stroke = 1.8, className = "" }: Props = $props();

  const paths: Record<string, string> = {
    circle: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z",
    home: "M3 10.5 12 3l9 7.5M5 9.5V21h14V9.5",
    settings:
      "M12 15.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4zM19.4 15a1.7 1.7 0 0 0 .34 1.88l.06.06-2.12 2.12-.06-.06a1.7 1.7 0 0 0-1.88-.34 1.7 1.7 0 0 0-1.03 1.56V20h-3v-.08A1.7 1.7 0 0 0 9.6 18.4a1.7 1.7 0 0 0-1.88.34l-.06.06-2.12-2.12.06-.06A1.7 1.7 0 0 0 5.94 15a1.7 1.7 0 0 0-1.56-1.03H4.3v-3h.08A1.7 1.7 0 0 0 5.94 9.9a1.7 1.7 0 0 0-.34-1.88L5.54 7.96 7.66 5.84l.06.06a1.7 1.7 0 0 0 1.88.34A1.7 1.7 0 0 0 10.63 4.7V4.6h3v.1a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.88-.34l.06-.06 2.12 2.12-.06.06a1.7 1.7 0 0 0-.34 1.88 1.7 1.7 0 0 0 1.56 1.03h.08v3h-.08A1.7 1.7 0 0 0 19.4 15z",
    plus: "M12 5v14M5 12h14",
    play: "M8 5l11 7-11 7z",
    back: "M15 18l-6-6 6-6",
    folder:
      "M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    trash: "M4 7h16M9 7V5h6v2M6 7l1 14h10l1-14M10 11v6M14 11v6",
    edit: "M4 20h4L19 9a2.1 2.1 0 0 0-3-3L5 17v3zM14 6l4 4",
    upload: "M12 16V4m0 0L7 9m5-5 5 5M4 20h16",
    refresh: "M20 12a8 8 0 1 1-2.3-5.7M20 4v5h-5",
    chevronUp: "M6 15l6-6 6 6",
    chevronDown: "M6 9l6 6 6-6",
    chevronRight: "M9 6l6 6-6 6",
    alert: "M12 4 3 20h18zM12 9v5M12 17.5v.5",
    check: "M4 12l5 5L20 6",
    info: "M12 8v.5M12 11v6",
    x: "M6 6l12 12M18 6 6 18",
    minimize: "M5 12h14",
    maximize: "M5 5h14v14H5z",
    restore: "M8 8h11v11H8zM5 16V5h11",
    clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2",
    package: "M4 7l8-4 8 4-8 4-8-4zM4 7v10l8 4 8-4V7M12 11v10",
    shield: "M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6z",
    database:
      "M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 6v6c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6",
    search: "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM17 17l4 4",
    spark: "M12 3l2.2 6.8L21 12l-6.8 2.2L12 21l-2.2-6.8L3 12l6.8-2.2z",
    save: "M5 3h11l3 3v15H5zM8 3v6h8V3M8 21v-7h8v7",
    copy: "M8 8h11v11H8zM5 16V5h11",
    eye: "M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z",
    file: "M6 3h8l4 4v14H6zM14 3v5h5",
    stop: "M8 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
    chart: "M4 20V4M4 20h16M8 16v-5M12 16V8M16 16v-3",
    download: "M12 4v11m0 0 4-4m-4 4-4-4M5 20h14",
    globe: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9S9.5 5.6 12 3z",
    arrowRight: "M4 12h15m0 0-5-5m5 5-5 5",
    link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1.5 1.5M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1.5-1.5",
    grip: "M9 6v.5M15 6v.5M9 12v.5M15 12v.5M9 18v.5M15 18v.5"
  };
</script>

<svg
  class={className}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={name === "play" || name === "stop" ? "currentColor" : "none"}
  stroke={name === "play" || name === "stop" ? "none" : "currentColor"}
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={paths[name] ?? paths.circle} />
</svg>
