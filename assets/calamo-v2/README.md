# Calamo Note artwork

The original Pennino master is a 100-unit square. Its ivory nib (#fbe8b6) and
petrol field (#07594f) use the approved V2 coordinates. Do not recenter the slit.

## Launchers

- Apple uses the unmasked, opaque 1024 px RGB files in app/apple.png,
  app/apple-dark.png and app/apple-tinted.png.
- Linux windows that apply their own mask use the matching app/linux.png,
  app/linux-dark.png or app/linux-tinted.png. These pairs intentionally contain
  the same RGB pixels. For a launcher that needs the silhouette use app/linux.svg
  or app/linux-shell.png with transparent corners.
- The SVG sources for the opaque variants are apple.svg, dark.svg and tinted.svg.
  Export at intrinsic size in sRGB and strip alpha only after checking opacity.
  The shell export retains alpha. The PNGs here were rasterized with Chromium.

## Controls

Except for the folder previews, use icons/*.svg as 24-unit template images in the Apple asset catalog. The paths
carry an explicit black 1.8-unit stroke, round caps and joins, and no fill,
except the nib of felt, which is solid. In Rust, filled("felt") gives the
indices of the paths to paint inside too.
Tint at display time. Keep the hit rectangle independent of the image size.
Names are lowercase with hyphens. The aliases gear/settings, star/favorite,
sidebar/library and pages/thumbnails share artwork.

Include native/calamo_paths.rs as a Rust module. Call paths("pen"), scale both
axes by the short side divided by 24 and translate to the top left of the
centered square. Positive y points down. Empty output means an unknown key.
Repeated endpoints indicate closed paths. Use round joins and caps. The very
short lines in grip and ellipsis are intentional dots.

For filled folders paint closed polygons in order. The first is the back and
the last closed polygon is the front. The full state has two intervening sheets.
The selected state ends with an open check stroke. A sloping lip marks the open
state. Use contrasting paper and check tints. The four complete folder SVGs preview
the states in color. SwiftUI tints the individual back, rear sheet, paper,
front and open lip masks and places the symbol or check over the pocket.

## Covers

The SVGs are scalable references for the shared native renderer. The four
design IDs are rosette, waves, orbit and leaf. Use a 540 × 750 canvas. Map
the original drawing by (3x, 3y + 30). Lines are #fff1ce at width 2.55.
The spine trough lies at x=38, the seam at x=27 and the elastic spans 464–491.
The six ground colors in palette order are #135954, #b55334, #283f65,
#766539, #62364c and #513120.

Keep the dynamic title in the native text layer with a center at x=264 and
a bottom edge of y=718. Fit the title in 385 units and truncate long text.
The SVG field calamo-title is intentionally empty. Its fallback baseline is
707. Use #fff4d7 and keep the text bed free of strong highlights, especially
on terracotta. At widths below about 80 px use the -mini references, omit
the seam, cloth and lettering, keep every third contour and increase the
stroke to 8.4 units. Show the accessible title next to the preview.

Leonardo is theme artwork, not a new storage ID. The mechanical engraving
uses parchment #f3e2be, sepia #573419 and brass #c4984d. On the same drawing
grid, place wheels at (65,128) and (125,69), with radii 40 and 23. Repeat
one tooth at equal angles 24 and 14 times respectively. Both wheels have
eight spokes. The miniature uses 12 and 8 teeth without hatching or guides.
The reference is illustrative, not a mechanical specification.

## Reproduction

Run python3 generate.py and python3 covers.py here to regenerate the vector
masters and the Rust module using the standard library. The PNG exports are
separate. To produce another combination in memory, import cover from covers
and call cover("leaf", "plum", "Field notes"). Palette keys are petrol,
earth, navy, olive, plum and walnut. Set mini=True for a small preview.
Use a distinct key argument per copy when inlining several SVGs in one page.
No runtime package, font file or external image is needed.
