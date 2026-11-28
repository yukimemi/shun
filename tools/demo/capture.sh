#!/usr/bin/env bash
set -euo pipefail

# This script runs only inside the recorder container.
root=/tmp/shun-demo
export HOME="$root/home" XDG_CONFIG_HOME="$root/home/.config"
export XDG_DATA_HOME="$root/data" XDG_CACHE_HOME="$root/cache"
export XDG_STATE_HOME="$root/state" XDG_RUNTIME_DIR="$root/runtime"
export XDG_DATA_DIRS=/usr/share GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1
mkdir -p "$XDG_CONFIG_HOME/shun" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR" "$HOME/Documents"
chmod 700 "$XDG_RUNTIME_DIR"
trap 'status=$?; if ((status)); then cat "$root/shun.log" "$root/openbox.log" >&2 || :; fi; jobs -pr | xargs -r kill; wait || :; rm -rf "$root"' EXIT
trap 'exit 130' INT TERM

cat > "$XDG_CONFIG_HOME/shun/config.toml" <<'TOML'
auto_start = false
desktop_integration = false
niri = false
update_check_interval = 0
hide_on_blur = false
window_width = 400
preview_width = 290
font_size = 15
max_items = 7
max_completions = 6
position_x = 15.0
position_y = 45.0
preview_search = false
preview_args = false
search_mode = "fuzzy_migemo"
[theme]
preset = "catppuccin-mocha"
[[apps]]
name = "Notes Editor"
path = "/usr/bin/true"
completion = "list"
completion_list = ["daily.md", "design.md", "draft.md", "ideas.md"]
[[apps]]
name = "Notes Export"
path = "/usr/bin/true"
[[apps]]
name = "Terminal"
path = "/usr/bin/true"
[[apps]]
name = "Workspace"
path = "/usr/bin/true"
[[scan_dirs]]
path = "~/Documents"
extensions = ["md"]
TOML
cat > "$XDG_CONFIG_HOME/shun/history.json" <<'JSON'
{"version":2,"entries":[{"key":"Notes Editor","count":12,"last_used":1700000000},{"key":"Notes Editor","args":["daily.md"],"count":8,"last_used":1700000100},{"key":"Notes Export","count":2,"last_used":1700000200}]}
JSON
cat > "$HOME/Documents/議事録.md" <<'MARKDOWN'
# Meeting notes

## Demo checklist
- Search with migemo
- Navigate with Ctrl+n
- Preview files in place

> Ready for review!
MARKDOWN
printf '# Project roadmap\n\n- Prototype\n- Review\n' > "$HOME/Documents/roadmap.md"

Xvfb -displayfd 3 -screen 0 720x420x24 -nolisten tcp 3>"$root/display" &
for ((i=0; i<100; i++)); do
    [[ -s "$root/display" ]] && break
    sleep .1
done
export DISPLAY=":$(cat "$root/display")"
xdpyinfo >/dev/null
openbox >"$root/openbox.log" 2>&1 &
xsetroot -solid '#141824'
xdotool mousemove 719 419
shun show >"$root/shun.log" 2>&1 &

# Wait for the native window and for its render geometry to stabilize.
window() {
    timeout 30 xdotool search --sync --onlyvisible --name '^shun$' | head -n 1
}
focus() {
    wid=$(window)
    xdotool windowactivate --sync "$wid"
}
settle() {
    sleep 1
    local previous='' current stable=0
    for ((i=0; i<60; i++)); do
        current=$(xdotool getwindowgeometry "$wid")
        if [[ "$current" == "$previous" ]]; then
            stable=$((stable+1))
            [[ $stable -ge 3 ]] && return
        else
            stable=0
        fi
        previous=$current
        sleep .2
    done
    echo 'Window geometry did not settle' >&2
    return 1
}
key() {
    [[ $(xdotool getactivewindow) == "$wid" ]]
    xdotool key --clearmodifiers "$@"
}
type_text() {
    [[ $(xdotool getactivewindow) == "$wid" ]]
    xdotool type --clearmodifiers --delay 75 "$1"
}
scene() { settle; sleep "$1"; }
show() { shun show; focus; settle; }

focus
settle
ffmpeg -hide_banner -loglevel error -f x11grab -framerate 10 -video_size 720x420 \
    -i "$DISPLAY" -an -c:v ffv1 -t 60 "$root/record.mkv" &
recorder=$!
sleep 1
type_text ntes
scene 2
key ctrl+n
scene 1
key ctrl+p Tab
scene 2
key ctrl+e
scene 1
key ctrl+u
type_text d
scene 2
show
type_text gijiroku
scene 2
key ctrl+shift+p
scene 3
show
type_text /theme
settle
key Tab
settle
type_text nord
scene 2
# Return only on the slash-command selection; never confirm an application.
key Return
sleep .5
show
type_text ntes
scene 2
kill -INT "$recorder"
wait "$recorder" || [[ $? == 255 ]]
ffmpeg -hide_banner -loglevel error -filter_threads 1 -i "$root/record.mkv" -vf 'palettegen=stats_mode=diff' "$root/palette.png"
ffmpeg -hide_banner -loglevel error -filter_complex_threads 1 -i "$root/record.mkv" -i "$root/palette.png" \
    -lavfi 'paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle' -loop 0 /result/shun.gif
[[ $(stat -c %s /result/shun.gif) -le 2000000 ]] || { echo 'GIF exceeds 2 MB' >&2; exit 1; }
ffprobe -v error -show_entries stream=width,height:format=duration,size -of default=noprint_wrappers=1 /result/shun.gif
