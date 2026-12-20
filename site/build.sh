#!/bin/sh
# Builds the static sane.ai site into site/dist, ready for any static host
# (for example Cloudflare Pages: build command "sh site/build.sh", output
# directory "site/dist"). It only copies files: the shared styles, scripts,
# font and Three.js come from the app's own static folder so there is one
# copy of each in the repository.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
app="$here/../crates/rain-gateway/static"
out="$here/dist"

rm -rf "$out"
mkdir -p "$out/static/fonts" "$out/static/vendor/three-0.187.0"

# robots.txt, llms.txt (a plain summary for AI assistants) and the IndexNow
# key file that lets Bing and others hear about new pages straight away.
cp "$here/index.html" "$here/404.html" "$here/sitemap.xml" "$here/"*.txt "$out/"
for page in rain talk imprint privacy; do
  mkdir -p "$out/$page"
  cp "$here/$page/index.html" "$out/$page/"
done
cp -R "$here/static/"* "$out/static/"
# The Android app, built by the Phone apps workflow on GitHub.
if [ -f "$here/download/rain-android.apk" ]; then
  mkdir -p "$out/download"
  cp "$here/download/rain-android.apk" "$out/download/"
  # The app checks this to offer an update; never kept in a cache.
  if [ -f "$here/download/version.json" ]; then cp "$here/download/version.json" "$out/download/"; fi
else
  echo "Note: site/download/rain-android.apk is missing, so the download link will 404." >&2
fi
cp "$here/_headers" "$out/_headers"
cp "$app/app.css" "$app/app.js" "$app/water.js" "$app/favicon.svg" "$out/static/"
cp "$app/fonts/"* "$out/static/fonts/"
cp "$app/vendor/three-0.187.0/three.module.js" \
   "$app/vendor/three-0.187.0/three.core.js" \
   "$app/vendor/three-0.187.0/LICENSE" "$out/static/vendor/three-0.187.0/"

# Each page asks for its styles and scripts by their content, so a browser
# or the host's cache never pairs a new page with old styles.
for f in "$out"/static/*.css "$out"/static/*.js; do
  name=$(basename "$f")
  v=$(sha256sum "$f" | cut -c1-10)
  for page in "$out"/*.html "$out"/*/index.html; do
    sed -i "s#/static/$name\"#/static/$name?v=$v\"#g" "$page"
  done
done

echo "Built $out"
