<!-- A word always stands beside it: it says nothing to a screen reader. -->
<span class="spinner" aria-hidden="true"></span>

<style>
  .spinner {
    display: inline-block;
    flex: none;
    width: 14px;
    height: 14px;
    vertical-align: -2px;
    border: 2px solid color-mix(in srgb, currentColor 25%, transparent);
    border-top-color: currentColor;
    border-radius: 50%;
    /* The delay keeps a quick load from flashing; opacity keeps the place from the start. */
    animation: spin 800ms linear infinite, appear 150ms ease-out 150ms backwards;
  }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes appear { from { opacity: 0; } }
</style>
