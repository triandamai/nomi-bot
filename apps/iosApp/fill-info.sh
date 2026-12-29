#!/bin/sh
# Run by Xcode. Puts the name, the version and the server from gradle.properties in the built app's Info.plist.
set -eu

value() { sed -n "s/^$1=//p" "$SRCROOT/../gradle.properties"; }
plist="$TARGET_BUILD_DIR/$INFOPLIST_PATH"
set_key() { /usr/libexec/PlistBuddy -c "Delete :$1" "$plist" 2>/dev/null || true; /usr/libexec/PlistBuddy -c "Add :$1 $2 $3" "$plist"; }

if [ "$CONFIGURATION" = "Release" ]; then
  server="${APP_SERVER_URL:-$(value app.serverUrl.release)}"
  case "$server" in
    https://*) ;;
    *) echo "error: Set app.serverUrl.release to an https address in apps/gradle.properties, or APP_SERVER_URL."; exit 1 ;;
  esac
else
  server="$(value app.serverUrl)"
  # Plain http, but only to this computer and the local network.
  set_key NSAppTransportSecurity dict ""
  /usr/libexec/PlistBuddy -c "Add :NSAppTransportSecurity:NSAllowsLocalNetworking bool true" "$plist"
fi

set_key CFBundleDisplayName string "$(value app.name)"
# The system uses this one when it asks the person something.
set_key CFBundleName string "$(value app.name)"
set_key ServerUrl string "$server"
set_key CFBundleShortVersionString string "$(value app.versionName)"
set_key CFBundleVersion string "$(value app.versionCode)"
