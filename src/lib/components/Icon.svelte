<script lang="ts">
  type Props = {
    name: string;
    size?: number;
    stroke?: number;
    className?: string;
    filled?: boolean;
  };
  let { name = "circle", size = 20, stroke = 1.8, className = "", filled = false }: Props = $props();

  const paths: Record<string, string> = {
    circle: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z",
    home: "M3 10.5 12 3l9 7.5M5 9.5V21h14V9.5",
    settings:
      "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915 M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
    plus: "M12 5v14M5 12h14",
    play: "M8 5l11 7-11 7z",
    back: "M15 18l-6-6 6-6",
    folder:
      "M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    trash: "M4 7h16M9 7V5h6v2M6 7l1 14h10l1-14M10 11v6M14 11v6",
    edit: "M4 20h4L19 9a2.1 2.1 0 0 0-3-3L5 17v3zM14 6l4 4",
    upload: "M12 16V4m0 0L7 9m5-5 5 5M4 20h16",
    export: "M12 16V4m0 0L7 9m5-5 5 5M4 20h16",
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
    lock: "M7 10V7a5 5 0 0 1 10 0v3M5 10h14v10H5zM12 14v3",
    database:
      "M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 6v6c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6",
    search: "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM17 17l4 4",
    heart:
      "M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1.1-1.1a5.5 5.5 0 0 0-7.8 7.8l1.1 1.1L12 21l7.8-7.5 1.1-1.1a5.5 5.5 0 0 0-.1-7.8z",
    shuffle: "M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5",
    tag: "M20.59 13.41 13.42 20.58a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82zM7 7h.01",
    spark: "M12 3l2.2 6.8L21 12l-6.8 2.2L12 21l-2.2-6.8L3 12l6.8-2.2z",
    save: "M5 3h11l3 3v15H5zM8 3v6h8V3M8 21v-7h8v7",
    copy: "M8 8h11v11H8zM5 16V5h11",
    eye: "M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z",
    file: "M6 3h8l4 4v14H6zM14 3v5h5",
    stop: "M8 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
    chart: "M4 20V4M4 20h16M8 16v-5M12 16V8M16 16v-3",
    download: "M12 4v11m0 0 4-4m-4 4-4-4M5 20h14",
    import: "M12 4v11m0 0 4-4m-4 4-4-4M5 20h14",
    monitor: "M4 5h16v10H4zM9 19h6M12 15v4",
    globe: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9S9.5 5.6 12 3z",
  arrowRight: "M4 12h15m0 0-5-5m5 5-5 5",
  panel: "M4 5h16v14H4zM9 5v14",
    link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1.5 1.5M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1.5-1.5",
    grip: "M4 9h16M4 15h16"
  };
</script>

<svg
  class={className}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={filled || name === "play" || name === "stop" ? "currentColor" : "none"}
  stroke={name === "play" || name === "stop" ? "none" : "currentColor"}
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={paths[name] ?? paths.circle} />
</svg>
