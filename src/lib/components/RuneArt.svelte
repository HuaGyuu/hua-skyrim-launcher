<script lang="ts">
  let { size = 150 }: { size?: number } = $props();
</script>

<svg
  class="rune-art-svg"
  width={size}
  height={size}
  viewBox="0 0 160 160"
  fill="none"
  aria-hidden="true"
>
  <circle cx="80" cy="80" r="66" stroke="currentColor" stroke-opacity="0.22" stroke-width="1.2" stroke-dasharray="88 18 34 18" />
  <circle cx="80" cy="80" r="53" stroke="currentColor" stroke-opacity="0.18" stroke-width="0.9" stroke-dasharray="4 7" />
  <path d="M80 18 142 80 80 142 18 80Z" stroke="currentColor" stroke-opacity="0.5" stroke-width="1.6" stroke-linejoin="round" />
  <path d="M80 38 90 70 122 80 90 90 80 122 70 90 38 80 70 70Z" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-opacity="0.5" stroke-width="0.8" />
  <path d="M80 18v124M18 80h124" stroke="currentColor" stroke-opacity="0.14" stroke-width="0.8" />
  <circle cx="80" cy="80" r="5" fill="currentColor" fill-opacity="0.65" />
  <circle cx="128" cy="47" r="1.8" fill="currentColor" fill-opacity="0.8" />
  <circle cx="34" cy="112" r="1.4" fill="currentColor" fill-opacity="0.55" />
</svg>
