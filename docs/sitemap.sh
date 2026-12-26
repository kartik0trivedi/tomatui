#!/usr/bin/env bash
# Write docs/book/sitemap.xml after `mdbook build docs`, for search engines.
set -euo pipefail
base="https://kartiktrivedi.in/tomatui/"
book="$(dirname "$0")/book"
cd "$book"
{
  echo '<?xml version="1.0" encoding="UTF-8"?>'
  echo '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">'
  find . -name '*.html' ! -name print.html ! -name 404.html ! -name toc.html \
    | sed 's|^\./||' | sort | while read -r page; do
      url="$base${page%index.html}"
      echo "  <url><loc>$url</loc></url>"
    done
  echo '</urlset>'
} > sitemap.xml
echo "sitemap.xml: $(grep -c '<loc>' sitemap.xml) pages"
