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
mkdir -p /result/frames/scenes
cleanup() {
    local status=$?
    if ((status)); then
        if [[ -n ${DISPLAY:-} ]]; then
            ffmpeg -hide_banner -loglevel error -y -f x11grab -draw_mouse 0 \
                -video_size 720x420 -i "$DISPLAY" -frames:v 1 /result/frames/failure.png || :
        fi
        cat "$root/shun.log" "$root/openbox.log" >&2 || :
    fi
    jobs -pr | xargs -r kill
    wait || :
    cp "$root/"*.log /result/frames/ 2>/dev/null || :
    rm -rf "$root"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

cp /usr/local/share/shun-demo/config.toml "$XDG_CONFIG_HOME/shun/config.toml"
cp /usr/local/share/shun-demo/history.json "$XDG_CONFIG_HOME/shun/history.json"
cp -R /usr/local/share/shun-demo/files/. "$HOME/Documents/"
find "$HOME/Documents" -type f -exec touch -d '2026-01-05 09:00:00 UTC' {} +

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
# Verify the rendered UI, not just the existence of the native window. OCR
# operates on the same private display captured by the video recorder.
scene_number=0
scene() {
    scene_number=$((scene_number+1))
    local label
    printf -v label 'scene-%02d' "$scene_number"
    verify_screen "$label" "$@"
}
ocr() {
    OMP_THREAD_LIMIT=1 tesseract "$1" stdout -l "$2" --psm "$3" 2>/dev/null |
        tr -d '[:space:]' | tr '[:upper:]' '[:lower:]'
}
verify_screen() {
    local label=$1 dwell=$2 text expected matched attempt
    shift 2
    local screenshot="/result/frames/scenes/$label.png"
    settle
    for ((attempt=0; attempt<8; attempt++)); do
        ffmpeg -hide_banner -loglevel error -y -filter_threads 1 -f x11grab -draw_mouse 0 \
            -video_size 720x420 -i "$DISPLAY" -frames:v 1 \
            "$screenshot"
        case "$label" in
            scene-07|scene-08)
                # The diagnostic screenshot contains the selected Japanese row,
                # but sparse page OCR misses it and mistakes the input caret for
                # letters. Require each expected string in its own UI region.
                local input candidate preview=''
                local input_crop='180:36:30:69' normalization='format=gray,format=rgb24,normalize'
                input=$(read_region "$screenshot" "$input_crop" eng 7 "$normalization")
                # The blinking caret can cause OCR to drop letters at 4x.
                # Read the same full line at another scale before rejecting it.
                if [[ "$input" != giji ]]; then
                    input=$(read_region "$screenshot" "$input_crop" eng 7 "$normalization" 3)
                fi
                candidate=$(read_region "$screenshot" '120:32:30:120' jpn 7)
                matched=false
                if [[ "$input" == giji && "$candidate" == 議事録 ]]; then
                    matched=true
                fi
                if [[ "$label" == scene-08 ]]; then
                    preview=$(read_region "$screenshot" '290:375:415:45' eng 6)
                    if [[ "$preview" != *meetingnotes* || "$preview" != *demochecklist* ]]; then
                        matched=false
                    fi
                fi
                text="input=$input candidate=$candidate preview=$preview"
                ;;
            scene-09|scene-12)
                # The selected slash-command description is too faint for sparse
                # page OCR. Read the name and description separately.
                local name description
                name=$(read_region "$screenshot" '105:30:30:120' eng 7)
                description=$(read_region "$screenshot" '270:30:140:120' eng 7 'format=gray,format=rgb24,normalize')
                text="name=$name description=$description"
                matched=false
                if [[ "$name" == *"$1"* && "${description%%\(*}" == *"$2"* ]]; then
                    matched=true
                fi
                ;;
            scene-13)
                # Run 47004781190 showed all three strings in scene-13.png,
                # but full-frame OCR missed them on every attempt. The crops
                # cover the visible query and result rows in that 720x420 frame.
                # Normalize each line independently before OCR.
                local query editor export_row
                local normalization='format=gray,format=rgb24,normalize'
                query=$(read_region "$screenshot" '180:36:30:69' eng 7 "$normalization")
                editor=$(read_region "$screenshot" '180:32:30:120' eng 7 "$normalization")
                export_row=$(read_region "$screenshot" '180:32:30:196' eng 7 "$normalization")
                text="query(180:36:30:69)=$query editor(180:32:30:120)=$editor export(180:32:30:196)=$export_row"
                matched=false
                if [[ "$query" == *"$1"* && "$editor" == *"$2"* && "$export_row" == *"$3"* ]]; then
                    matched=true
                fi
                ;;
            *)
                ffmpeg -hide_banner -loglevel error -y -filter_threads 1 -i "$screenshot" -vf 'scale=1440:840:flags=lanczos' "$root/check.png"
                text=$(ocr "$root/check.png" eng+jpn 11)
                matched=true
                for expected in "$@"; do
                    if [[ "$text" != *"$expected"* ]]; then
                        matched=false
                        break
                    fi
                done
                ;;
        esac
        printf '%s attempt %d: expected [%s], OCR [%s]\n' "$label" "$((attempt+1))" "$*" "$text" | tee -a /result/frames/scenes/ocr.log
        if "$matched"; then
            sleep "$dwell"
            return
        fi
        # Avoid repeatedly sampling the same phase of the blinking input caret.
        if ((attempt % 2)); then
            sleep .7
        else
            sleep .3
        fi
    done
    printf 'Scene missing visible text: %s\nOCR: %s\n' "$*" "$text" >&2
    return 1
}
read_region() {
    local scale=${6:-4}
    ffmpeg -hide_banner -loglevel error -y -filter_threads 1 -i "$1" \
        -vf "crop=$2${5:+,$5},scale=iw*$scale:ih*$scale:flags=lanczos,format=gray,negate" "$root/region.png"
    ocr "$root/region.png" "$3" "$4"
}
show() { shun show; focus; settle; }

focus
scene 0 noteseditor notesexport
ffmpeg -hide_banner -loglevel error -f x11grab -framerate 10 -video_size 720x420 \
    -i "$DISPLAY" -an -c:v ffv1 "$root/record.mkv" &
recorder=$!
sleep 1
type_text ntes
scene 2 ntes noteseditor notesexport
key ctrl+n
scene 1 ntes noteseditor notesexport
key ctrl+p Tab
scene 2 noteseditor daily.md history design.md
key ctrl+e
scene 1 noteseditor daily.md
key ctrl+u
type_text d
scene 2 noteseditor design.md draft.md
show
verify_screen reset-after-args 0 noteseditor notesexport roadmap
type_text giji
scene 2 giji 議事録
key ctrl+shift+p
scene 3 giji 議事録 meetingnotes demochecklist
show
type_text /theme
scene 0 /theme current:catppuccin-mocha
key Tab
scene 0 /theme catppuccin
type_text nord
scene 2 /theme nord
# Return only on the slash-command selection; never confirm an application.
key Return
sleep .5
show
type_text /theme
scene 0 /theme current:nord
show
type_text ntes
scene 2 ntes noteseditor notesexport
kill -INT "$recorder"
wait "$recorder" || [[ $? == 255 ]]
ffmpeg -hide_banner -loglevel error -filter_threads 1 -i "$root/record.mkv" -vf 'palettegen=stats_mode=diff' "$root/palette.png"
ffmpeg -hide_banner -loglevel error -filter_complex_threads 1 -i "$root/record.mkv" -i "$root/palette.png" \
    -lavfi 'paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle' -loop 0 /result/shun.gif
if [[ ${DEMO_FRAMES:-0} == 1 ]]; then
    ffmpeg -hide_banner -loglevel error -i /result/shun.gif -vf 'fps=1,scale=640:-1:flags=lanczos' /result/frames/frame-%02d.png
fi
ffprobe -v error -show_entries stream=width,height:format=duration,size -of default=noprint_wrappers=1 /result/shun.gif
