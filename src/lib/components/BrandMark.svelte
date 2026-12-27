<script lang="ts">
  let { size = 26 }: { size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 64 64"
  aria-hidden="true"
  class="brand-mark-svg"
>
  <circle cx="32" cy="32" r="29" fill="none" stroke="currentColor" stroke-opacity="0.2" stroke-width="1.5" />
  <path d="M32 5 59 32 32 59 5 32Z" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linejoin="round" opacity="0.9" />
  <path
    d="M32 13 38 26 51 32 38 38 32 51 26 38 13 32 26 26Z"
    fill="currentColor"
    fill-opacity="0.92"
  />
  <path d="M32 13v38M13 32h38" stroke="var(--brand-ink, #0b1019)" stroke-opacity="0.5" stroke-width="1.6" />
  <circle cx="32" cy="32" r="4" fill="var(--brand-ink, #0b1019)" />
</svg>
