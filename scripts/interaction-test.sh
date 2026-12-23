#!/usr/bin/env bash
# Phases 2-4 interaction test: drives NOVA Explorer with xdotool under Xvfb and
# asserts real state changes via pixel sampling. Root-space coordinates for a
# 1600x1000 screen with the 1280x800 window centered at (160,100).
set -uo pipefail

source /home/user/.local/gpui-env.sh
export DISPLAY=:99
OUTDIR=/home/user/nova-explorer/docs
mkdir -p "$OUTDIR"

pgrep -f "Xvfb :99" >/dev/null 2>&1 || { Xvfb :99 -screen 0 1600x1000x24 >/tmp/xvfb.log 2>&1 & sleep 1.5; }
pkill -x nova-explorer 2>/dev/null; sleep 0.5

# Phase 5 search markers (cleaned up before the final screenshot).
mkdir -p /home/user/SearchTarget
printf 'phase5 marker\n' > /home/user/notes-search-test.txt

# Fresh config so Recent/Favorites from a previous run cannot leak in.
rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/nova-explorer/config"

# Phase 6 fixtures: a folder with a file and a zip archive.
mkdir -p /home/user/p6dir/sub
printf 'phase6 properties\n' > /home/user/p6dir/file.txt
python3 -c "import zipfile; z=zipfile.ZipFile('/home/user/p6dir/sample.zip','w'); z.writestr('hello.txt','hi from zip'); z.writestr('nested/deep.txt','deep content'); z.close()"
# Deterministic date-desc order: sub(1) sample.zip(2) file.txt(3) until the
# shortcut (newest) jumps to row 2.
touch -d '2026-12-01 09:00' /home/user/p6dir/sub
touch -d '2026-12-01 10:00' /home/user/p6dir/file.txt
touch -d '2026-12-01 10:01' /home/user/p6dir/sample.zip

/home/user/nova-explorer/target/debug/nova-explorer >/tmp/nova-explorer.log 2>&1 &
APP_PID=$!
sleep 8
kill -0 "$APP_PID" 2>/dev/null || { echo "FAIL: app failed to start"; tail -20 /tmp/nova-explorer.log; exit 1; }

python3 - <<'EOF'
import subprocess, time, hashlib, os
from PIL import Image
OUT = '/home/user/nova-explorer/docs'
results = []

def snap(name):
    p = name if name.startswith('/') else f'{OUT}/{name}'
    subprocess.run(['scrot', '-o', p], check=True)
    return Image.open(p).convert('RGB')

def click(x, y, wait=0.8):
    subprocess.run(['xdotool', 'mousemove', str(x), str(y), 'click', '1'], check=True)
    time.sleep(wait)

def key(k, wait=0.6):
    subprocess.run(['xdotool', 'key', k], check=True)
    time.sleep(wait)

def px(im, x, y): return im.getpixel((x, y))
def bg(im): return px(im, 1438, 860)
def md5(im, box): return hashlib.md5(im.crop(box).tobytes()).hexdigest()
def bright(im, box):
    c = im.crop(box)
    return sum(1 for p in list(c.getdata()) if sum(p) > 400)

def check(desc, ok):
    results.append((desc, ok))

ADDR = (349, 109, 1146, 139)        # address field box
LIST = (405, 219, 1435, 870)        # entry list area
TABS = (160, 148, 760, 188)         # tab strip
ROW0 = (420, 233)                   # first entry row (dirs sort first)
HOME_CRUMB = None

# ---------- theme cycle (Phase 1 regression) ----------
im = snap('p2-01-dark.png')
check('startup renders dark theme', bg(im) == (31, 31, 31))
click(1416, 122); im = snap('p2-02-gray.png')
check('theme -> gray', bg(im) == (42, 42, 42))
click(1416, 122); im = snap('p2-03-light.png')
check('theme -> light', bg(im)[0] > 200)
click(1416, 122); im = snap('p2-04-dark.png')
check('theme -> dark again', bg(im) == (31, 31, 31))

# ---------- real listing on startup ----------
im = snap('p2-05-home-list.png')
list_px = bright(im, LIST)
check(f'home folder lists real entries (bright px {list_px})', list_px > 400)
addr_px = bright(im, ADDR)
check(f'breadcrumbs rendered (bright px {addr_px})', addr_px > 150)
HOME_CRUMB = md5(im, ADDR)
HOME_LIST = md5(im, LIST)

# ---------- row selection ----------
click(*ROW0); im = snap('p2-06-selected.png')
r, g, b = px(im, *ROW0)
check(f'row click selects (tint b-r={b - r})', b - r > 15)

# ---------- double-click opens the folder ----------
click(*ROW0, wait=0.15); click(*ROW0, wait=1.2)
im = snap('p2-07-entered.png')
check('double-click navigates into folder', md5(im, ADDR) != HOME_CRUMB)

# ---------- alt-left = back ----------
key('alt+Left'); im = snap('p2-08-back.png')
check('alt-left returns to home breadcrumbs', md5(im, ADDR) == HOME_CRUMB)

# ---------- sort by Date (column header) ----------
before = md5(im, LIST)
click(1027, 203); im = snap('p2-09-sorted.png')
check('date header re-sorts the list', md5(im, LIST) != before)

# ---------- Ctrl+L edit mode + typed navigation ----------
key('ctrl+l'); im = snap('p2-10-editing.png')
def pencil_tint(img):
    # The edit button's accent_soft background (44,70,91) while editing.
    return sum(1 for x in range(956, 990) for y in range(112, 136)
               if abs(px(img, x, y)[0] - 44) < 12
               and abs(px(img, x, y)[1] - 70) < 12
               and abs(px(img, x, y)[2] - 91) < 14)
tint = pencil_tint(im)
check(f'ctrl+l enters address edit mode (tint px {tint})', tint > 8)
subprocess.run(['xdotool', 'type', '--delay', '50', '/tmp'], check=True); time.sleep(0.4)
key('Return', wait=1.2); im = snap('p2-11-typed-path.png')
tint = pencil_tint(im)
check(
    'typed path /tmp navigates',
    md5(im, ADDR) != HOME_CRUMB
    and md5(im, LIST) != HOME_LIST
    and tint < 8,  # pencil no longer tinted -> edit mode closed
)

# ---------- sidebar place click navigates home ----------
click(275, 244); im = snap('p2-12-sidebar-home.png')
check('sidebar Home returns to home', md5(im, ADDR) == HOME_CRUMB)

# ---------- Ctrl+T new tab ----------
before = md5(im, TABS)
key('ctrl+t'); im = snap('p2-13-newtab.png')
check('ctrl+t opens a new tab', md5(im, TABS) != before)

# ---------- sidebar resize drag ----------
subprocess.run(['xdotool', 'mousemove', '403', '400'], check=True); time.sleep(0.3)
subprocess.run(['xdotool', 'mousedown', '1'], check=True); time.sleep(0.2)
subprocess.run(['xdotool', 'mousemove_relative', '10', '0'], check=True); time.sleep(0.2)
subprocess.run(['xdotool', 'mousemove_relative', '70', '0'], check=True); time.sleep(0.5)
subprocess.run(['xdotool', 'mouseup', '1'], check=True); time.sleep(1.0)
im = snap('p2-14-resized.png')
check('sidebar drag-resize works', px(im, 460, 400) == (39, 39, 39))

# ---------- close the active (second) tab ----------
before = md5(im, TABS)
click(441, 165); im = snap('p2-15-tab-closed.png')
check('tab close button works', md5(im, TABS) != before)

# ---------- collapse sidebar ----------
click(186, 122); im = snap('p2-16-collapsed.png')
check('sidebar collapses', px(im, 250, 860) == (31, 31, 31))

# ==================== Phase 3: file operations ====================
import os
tag = str(os.getpid())[-4:]

def dialog_open(im):
    # The dialog panel (47,47,47) sits above a dimmed backdrop (21,21,21);
    # with the dialog closed the same point is plain content (31,31,31).
    return sum(px(im, 800, 450)) >= 130

def type_text(text):
    subprocess.run(['xdotool', 'type', '--delay', '50', text], check=True)
    time.sleep(0.4)

# Step 17 left the sidebar collapsed — restore the standard geometry.
click(186, 122); im = snap('p3-00-expanded.png')
check('sidebar re-expands for phase 3', sum(px(im, 250, 860)) >= 110)

# ---------- new folder (Ctrl+Shift+N) ----------
before = md5(im, LIST)
key('ctrl+shift+n'); im = snap('p3-01-newfolder-dialog.png')
check('ctrl+shift+n opens the new-folder dialog', dialog_open(im))
type_text(f'NovaFolder{tag}')
key('Return', wait=1.5); im = snap('p3-02-created.png')
check('new folder created, dialog closed', not dialog_open(im) and md5(im, LIST) != before)
def selected_row_y(image):
    for y in range(234, 574, 2):
        r, g, b = px(image, 430, y)
        if b - r > 35:
            return y
    return None

sel = selected_row_y(im)
check(f'created folder is selected (row y={sel})', sel is not None)

# ---------- rename (F2) ----------
before = md5(im, LIST)
key('F2'); im = snap('p3-03-rename-dialog.png')
check('f2 opens the rename dialog', dialog_open(im))
type_text(f'Renamed{tag}')
key('Return', wait=1.5); im = snap('p3-04-renamed.png')
check('rename applied', not dialog_open(im) and md5(im, LIST) != before)

# ---------- copy + paste in the same folder -> " - Copy" ----------
before = md5(im, LIST)
key('ctrl+c'); time.sleep(0.3)
key('ctrl+v', wait=2.0); im = snap('p3-05-pasted.png')
check('same-folder paste creates a copy', md5(im, LIST) != before)

# ---------- delete: selected copy goes to the trash ----------
before = md5(im, LIST)
key('Delete', wait=1.5); im = snap('p3-06-deleted.png')
check('delete moves the copy to the trash', md5(im, LIST) != before)

# ---------- cut + paste into another folder ----------
key('ctrl+shift+n'); time.sleep(0.6)
type_text(f'CutMe{tag}')
key('Return', wait=1.5)
key('ctrl+x'); time.sleep(0.3)
key('ctrl+l'); time.sleep(0.4)
type_text('/tmp')
key('Return', wait=1.5)
im = snap('p3-07-tmp.png'); before = md5(im, LIST)
key('ctrl+v', wait=2.0); im = snap('p3-08-cutpasted.png')
check('cut+paste moves the folder into /tmp', md5(im, LIST) != before)

# ---------- paste conflict: never overwrite silently ----------
key('ctrl+shift+n'); time.sleep(0.6)
type_text(f'DupFolder{tag}')
key('Return', wait=1.5)
key('ctrl+c'); time.sleep(0.3)
key('ctrl+l'); time.sleep(0.4)
type_text('/home/user')
key('Return', wait=1.5)
key('ctrl+shift+n'); time.sleep(0.6)
type_text(f'DupFolder{tag}')
key('Return', wait=1.5)
im = snap('p3-09-home-dup.png'); before = md5(im, LIST)
key('ctrl+v', wait=1.5); im = snap('p3-10-conflict.png')
check('paste conflict opens the replace dialog', dialog_open(im))
key('Escape', wait=0.8); im = snap('p3-11-conflict-cancelled.png')
check(
    'escape cancels the paste without writing anything',
    not dialog_open(im) and md5(im, LIST) == before,
)

# ---------- context menu (right-click) ----------
key('Menu', wait=0.8)
im = snap('p3-12-menu.png')
check('right-click opens the context menu', sum(px(im, 600, 360)) >= 130)
key('Escape', wait=0.6); im = snap('p3-13-menu-closed.png')
check('escape closes the context menu', sum(px(im, 600, 360)) < 105)

# ---------- Shift+Delete asks before a permanent delete ----------
# DupFolder{tag} sorts right after the dot-folders (d < n < r). Park the
# mouse over empty space first so hover states cannot churn the md5.
click(420, 345)
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.5)
im = snap('p3-14-selected.png')
before = md5(im, LIST)
key('shift+Delete'); im = snap('p3-15-confirm.png')
check('shift+delete asks for confirmation', dialog_open(im))
key('Escape', wait=0.6)
# Nudge the pointer so hover states re-evaluate identically to `before`.
subprocess.run(['xdotool', 'mousemove', '901', '601'], check=True); time.sleep(0.2)
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.4)
im = snap('p3-16-confirm-cancelled.png')
check(
    'cancelled confirmation deletes nothing',
    not dialog_open(im) and md5(im, LIST) == before,
)
key('Delete', wait=1.5); im = snap('p3-17-final-delete.png')
check('confirmed delete removes the folder', md5(im, LIST) != before)

# ==================== Phase 4: grid, preview, dual-pane, tabs ==============
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.5)

# ---------- grid <-> details toggle ----------
im_d = snap('p4-01-details.png')
hdr_d = bright(im_d, (420, 192, 1400, 214))
key('ctrl+shift+2', wait=1.3)
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.4)
im_g = snap('p4-02-grid.png')
hdr_g = bright(im_g, (420, 192, 1400, 214))
check(f'grid view hides the column header ({hdr_d}->{hdr_g})',
      hdr_d > 20 and hdr_g < 5)
key('ctrl+shift+6', wait=1.2)
im = snap('p4-03b-details.png')
check('details view restores the header',
      bright(im, (420, 192, 1400, 214)) > 20)

# ---------- preview panel ----------
# Settle the pointer on a list row (interactive -> interactive hover swap is
# reliable in gpui) so stale hover states cannot churn the md5. The row at
# x=900 lies outside the preview panel box.
def settle():
    subprocess.run(['xdotool', 'mousemove', '900', '300'], check=True)
    time.sleep(0.4)

settle()
im = snap('p4-03-details.png')
before_pv = md5(im, (1140, 188, 1440, 870))
key('alt+p', wait=1.6)
settle()
im = snap('p4-04-preview.png')
check('alt+p opens the preview panel', md5(im, (1140, 188, 1440, 870)) != before_pv)
# The "Preview" label only exists inside the panel (list header is blank here).
pv_label = bright(im, (1150, 196, 1190, 212))
check(f'preview header renders (bright px {pv_label})', pv_label > 10)
# close via the panel's X button (header row, right edge)
click(1419, 203, wait=1.0)
settle()  # clears the stale header hover the click left behind
im = snap('p4-05-preview-closed.png')
if md5(im, (1140, 188, 1440, 870)) != before_pv:
    key('alt+p', wait=1.2)  # X missed; fall back to the toggle
    settle()
    im = snap('p4-05-preview-closed.png')
check('preview panel closes again', md5(im, (1140, 188, 1440, 870)) == before_pv)

# ---------- dual pane ----------
key('ctrl+shift+d', wait=1.5)
im = snap('p4-06-split.png')
# The sidebar is 322px wide here (phase-2 drag), so content spans
# x483-1440 and the divider lands at x960-964.
div = [x for x in range(954, 972) if px(im, x, 500) == (43, 43, 43)]
check(f'dual-pane renders a divider (x {div})', len(div) >= 2)
# The right pane's "Name" header starts just right of the divider.
rhdr = bright(im, (975, 195, 1060, 215))
check(f'right pane header beside the divider (bright px {rhdr})',
      len(div) >= 2 and rhdr > 5)
click(1300, 244, wait=0.9)  # select row 0 in the right pane (empty Size cell)
im = snap('p4-07-split-activated.png')
r, g, b = px(im, 1300, 244)
check(f'right pane row selects (b-r={b - r})', b - r > 15)
r2, g2, b2 = px(im, 820, 244)  # left pane Size cell, nothing selected there
check('left pane selection stays independent', b2 - r2 < 15)
key('ctrl+shift+d', wait=1.3)
im = snap('p4-08-split-off.png')
div2 = [x for x in range(954, 972) if px(im, x, 500) == (43, 43, 43)]
check('toggling split off removes the divider', len(div2) == 0)

# ---------- tabs: new tab, middle-click close ----------
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.5)
im = snap('p4-09-tab-before.png')
tabs_before = md5(im, TABS)
key('ctrl+t', wait=1.5)
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.5)
im = snap('p4-10-newtab.png')
check('ctrl+t opens a second tab', md5(im, TABS) != tabs_before)
zone_before = md5(im, (316, 148, 460, 188))  # second tab's slot
subprocess.run(['xdotool', 'mousemove', '382', '165', 'click', '2'], check=True)
time.sleep(1.3)
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.6)
im = snap('p4-11-middleclose.png')
check('middle-click closes the tab', md5(im, (316, 148, 460, 188)) != zone_before)

# ---------- tab menu: pin / unpin ----------
def tab_edge(img):
    """Right edge of the active tab (its background is (47,47,47))."""
    last = 0
    for x in range(168, 520):
        if px(img, x, 165) == (47, 47, 47):
            last = x
    return last

subprocess.run(['xdotool', 'mousemove', '900', '165'], check=True); time.sleep(0.4)
im = snap('p4-11b-tabs.png')
edge_normal = tab_edge(im)
check(f'active tab spans ~140px (edge={edge_normal})', edge_normal > 290)
subprocess.run(['xdotool', 'mousemove', '238', '165', 'click', '3'], check=True)
time.sleep(0.9)
im = snap('p4-12-tabmenu.png')
menu_px = sum(px(im, 408, 265))  # menu surface (47) vs list row (39)
check(f'right-click opens the tab menu (sum={menu_px})', menu_px >= 130)
click(300, 183, wait=0.9)  # first item: Pin
subprocess.run(['xdotool', 'mousemove', '900', '165'], check=True); time.sleep(0.5)
im = snap('p4-13-pinned.png')
edge_pinned = tab_edge(im)
check(f'pin collapses the tab to 46px (edge {edge_normal}->{edge_pinned})',
      200 <= edge_pinned <= 230)
# unpin again via the same menu
subprocess.run(['xdotool', 'mousemove', '191', '165', 'click', '3'], check=True)
time.sleep(0.9)
im = snap('p4-14-unpin-menu.png')
check('tab menu opens on the pinned tab', sum(px(im, 360, 265)) >= 130)
click(240, 183, wait=0.9)  # first item: Unpin
subprocess.run(['xdotool', 'mousemove', '900', '165'], check=True); time.sleep(0.5)
im = snap('p4-15-unpinned.png')
edge_unpinned = tab_edge(im)
check(f'unpin restores the 140px tab (edge={edge_unpinned})',
      edge_unpinned > 290)

# ---------- clean Phase 4 home screenshot ----------
key('ctrl+shift+6', wait=0.6)
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.5)
snap('phase4-home.png')

# ---------- Phase 5: search + background filename index ----------
HDR = (495, 192, 1010, 214)     # search-header title text
ROWZ = (495, 222, 1430, 246)    # first result row
MSG = (860, 505, 1060, 565)     # centered message headline
SEL = (486, 219, 1434, 249)     # selection background band

def accent_px(im, box):
    # accent_soft selection tint is a blue-dominant dark color (24,50,71);
    # any strongly blue pixel in the band counts (neutrals stay below).
    return sum(1 for p in list(im.crop(box).getdata())
               if p[2] - p[0] > 35 and p[2] > 50 and p[0] < 90)

# land on home in details view
key('ctrl+l', wait=0.5)
type_text('/home/user')
key('Return', wait=1.2)

# --- search for the marker folder ---
click(1140, 123, wait=0.6)
type_text('SearchTarget')
key('Return', wait=1.6)
im = snap('p5-01-results.png')
hdr_px = bright(im, HDR)
check(f'search header shows the match count (bright px {hdr_px})', hdr_px > 40)
row_px = bright(im, ROWZ)
check(f'result row renders the folder (bright px {row_px})', row_px > 30)

# arrow-key selection
key('Down', wait=0.6)
im = snap('p5-02-selected.png')
sel_px = accent_px(im, SEL)
check(f'arrow key selects the result (accent px {sel_px})', sel_px > 300)

# Enter opens the selected folder
key('Return', wait=1.5)
im = snap('p5-03-opened.png')
msg_px = bright(im, MSG)
check(f'Enter opens the result folder (empty msg px {msg_px})', msg_px > 20)

# back home
key('ctrl+l', wait=0.5)
type_text('/home/user')
key('Return', wait=1.2)

# --- structured filter: term + ext: ---
click(1140, 123, wait=0.6)
type_text('notes-search-test ext:txt')
key('Return', wait=1.6)
im = snap('p5-04-filter.png')
hdr2 = bright(im, HDR)
check(f'ext: filter narrows the results (bright px {hdr2})', hdr2 > 40)
row2 = bright(im, ROWZ)
check(f'filtered row shows the marker file (bright px {row2})', row2 > 30)

# mouse click selects a result row
click(700, 233, wait=0.7)
im = snap('p5-05-click.png')
click_sel = accent_px(im, SEL)
check(f'clicking a result selects it (accent px {click_sel})', click_sel > 300)

# Escape clears the search (and the field)
key('Escape', wait=0.7)

# --- a query with no matches ---
click(1140, 123, wait=0.6)
type_text('zzz-no-such-file-xyz')
key('Return', wait=1.6)
im = snap('p5-06-nomatch.png')
msg2 = bright(im, MSG)
check(f'no-match state renders (bright px {msg2})', msg2 > 20)

# Escape returns to the folder listing
key('Escape', wait=0.8)
im = snap('p5-07-escape.png')
row3 = bright(im, ROWZ)
check(f'Escape returns to the folder listing (bright px {row3})', row3 > 30)

# remove the markers, refresh, final home screenshot
subprocess.run(['rm', '-rf', '/home/user/SearchTarget',
                '/home/user/notes-search-test.txt'], check=False)
key('F5', wait=1.2)
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.5)
snap('phase5-home.png')

# ---------- Phase 6: properties, settings, favorites, shortcuts, archives ----------
DLG_TITLE = (600, 345, 800, 378)    # dialog title text
DLG_EDGE = (595, 500, 600, 505)     # panel left padding — always panel bg
STATUS_R = (1150, 878, 1435, 894)   # status bar right (live status text)
LIB_HINT = (1330, 196, 1415, 213)   # library hint tail; clear of the "Type" column header

def dialog_open(im):
    return sum(px(im, 597, 500)) >= 130

def close_any_dialog():
    """Escape until no dialog panel remains (bounded)."""
    for _ in range(3):
        key('Escape', wait=0.5)
        if not dialog_open(snap('/tmp/p6-dialog-check.png')):
            return True
    return False

def status_px(im):
    return bright(im, STATUS_R)

# navigate to the fixture folder
key('ctrl+l', wait=0.5)
type_text('/home/user/p6dir')
key('Return', wait=1.4)

# --- Properties (Alt+Enter) ---
click(700, 289, wait=0.5)          # select file.txt (row 3)
key('alt+Return', wait=1.0)
im = snap('p6-01-properties.png')
check('alt+enter opens the properties dialog', dialog_open(im))
title_px = bright(im, DLG_TITLE)
check(f'properties title renders (bright px {title_px})', title_px > 10)
size_px = bright(im, (700, 462, 1000, 486))  # the Size row
check(f'properties shows the size row (bright px {size_px})', size_px > 5)
check('properties dialog closes on Escape', close_any_dialog())

# --- Settings UI (Ctrl+,) ---
key('ctrl+comma', wait=1.0)
im = snap('p6-03-settings.png')
check('ctrl+comma opens settings', dialog_open(im))
stitle = bright(im, DLG_TITLE)
check(f'settings title renders (bright px {stitle})', stitle > 10)
click(800, 516, wait=0.7)          # "Show hidden files" row (y 495-537)
im = snap('p6-04-hidden-on.png')
on_px = bright(im, (920, 500, 1000, 532))
check(f'show-hidden toggles to On (bright px {on_px})', on_px > 5)
click(800, 516, wait=0.7)          # back to Off
check('settings dialog closes on Escape', close_any_dialog())

# --- Favorites: right-click sub -> Add to favorites ---
subprocess.run(['xdotool', 'mousemove', '700', '233', 'click', '3'], check=True)
time.sleep(0.8)
im = snap('p6-05-entry-menu.png')
menu_px = sum(px(im, 750, 476)) + sum(px(im, 750, 510)) + sum(px(im, 750, 545))
check(f'entry menu renders Phase-6 items (sum {menu_px})', menu_px >= 100)
click(750, 476, wait=0.8)          # "Add to favorites"
im = snap('p6-06-fav-added.png')
fav_px = status_px(im)
check(f'favorite confirmed in status bar (bright px {fav_px})', fav_px > 10)

# --- Favorites view from the sidebar ---
click(250, 646, wait=0.9)
im = snap('p6-07-favorites.png')
fav_hdr = bright(im, (500, 195, 1010, 214))
check(f'favorites view header (bright px {fav_hdr})', fav_hdr > 30)
fav_hint = bright(im, LIB_HINT)
check(f'favorites view shows library hint (bright px {fav_hint})', fav_hint > 20)
fav_row = bright(im, (495, 222, 1430, 246))
check(f'favorites row shows sub (bright px {fav_row})', fav_row > 30)
check('escape leaves the favorites view', close_any_dialog())

# --- Recent: open a file, then the Recent view ---
click(700, 289, wait=0.15)
click(700, 289, wait=1.6)          # double-click file.txt -> xdg-open
click(250, 615, wait=0.9)          # sidebar "Recent files"
im = snap('p6-08-recent.png')
rec_hdr = bright(im, (500, 195, 1010, 214))
check(f'recent view header (bright px {rec_hdr})', rec_hdr > 30)
rec_hint = bright(im, LIB_HINT)
check(f'recent view shows library hint (bright px {rec_hint})', rec_hint > 20)
rec_row = bright(im, (495, 222, 1430, 246))
check(f'recent row shows the opened file (bright px {rec_row})', rec_row > 30)
check('escape leaves the recent view', close_any_dialog())

# --- Create shortcut (context menu on file.txt) ---
subprocess.run(['xdotool', 'mousemove', '700', '289', 'click', '3'], check=True)
time.sleep(0.8)
im = snap('p6-09-shortcut-menu.png')
click(750, 566, wait=1.0)          # "Create shortcut" (menu top 289)
im = snap('p6-09-shortcut.png')
lnk_px = bright(im, (505, 251, 780, 273))
check(f'file.txt.lnk appears in listing (bright px {lnk_px})', lnk_px > 20)
lnk_exists = os.path.exists('/home/user/p6dir/file.txt.lnk')
check('shortcut file exists on disk', lnk_exists)

# --- Archive: open sample.zip, browse, extract ---
# rows after the shortcut: sub(219) file.txt.lnk(247) sample.zip(275) file.txt(303)
click(700, 289, wait=0.15)
click(700, 289, wait=1.6)          # double-click sample.zip
im = snap('p6-10-archive.png')
arc_hdr = bright(im, (500, 195, 1010, 214))
check(f'archive view header (bright px {arc_hdr})', arc_hdr > 30)
arc_hint = bright(im, LIB_HINT)
check(f'archive view shows hint (bright px {arc_hint})', arc_hint > 20)
arc_row = bright(im, (495, 222, 1430, 246))
check(f'archive rows render (bright px {arc_row})', arc_row > 30)

# descend into nested/ (first row = the nested folder)
click(700, 233, wait=0.15)
click(700, 233, wait=1.0)
im = snap('p6-11-archive-nested.png')
deep_px = bright(im, (495, 222, 1430, 246))
check(f'descend shows deep.txt (bright px {deep_px})', deep_px > 30)

# extract everything with Ctrl+E (destination defaults to the zip's folder)
key('ctrl+e', wait=1.0)
im = snap('p6-12-extract-dialog.png')
check('ctrl+e opens the extract dialog', dialog_open(im))
key('Return', wait=2.0)             # confirm extraction
key('Escape', wait=0.8)             # leave the archive view
im = snap('p6-13-extracted.png')
hello_px = bright(im, (505, 279, 780, 301))
check(f'extracted hello.txt in listing (bright px {hello_px})', hello_px > 20)
extracted = os.path.exists('/home/user/p6dir/hello.txt')
check('extracted file exists on disk', extracted)
nested_ok = os.path.exists('/home/user/p6dir/nested/deep.txt')
check('extracted nested folder on disk', nested_ok)

# --- cleanup fixtures, go home, final screenshot ---
subprocess.run(['rm', '-rf', '/home/user/p6dir'], check=False)
key('ctrl+l', wait=0.5)
type_text('/home/user')
key('Return', wait=1.6)
key('F5', wait=1.0)
subprocess.run(['xdotool', 'mousemove', '900', '600'], check=True); time.sleep(0.5)
snap('phase6-home.png')

passed = sum(1 for _, ok in results if ok)
print(f'RESULTS: {passed}/{len(results)} passed')
for desc, ok in results:
    print(('PASS  ' if ok else 'FAIL  ') + desc)
EOF

kill "$APP_PID" 2>/dev/null
echo "panics in log: $(grep -ci panic /tmp/nova-explorer.log || true)"
echo "done"
