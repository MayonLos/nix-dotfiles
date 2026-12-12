#!/usr/bin/env bash
set -euo pipefail

unset DISPLAY WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS SWAYSOCK
export HOME="$TMPDIR/home" XDG_CONFIG_HOME="$TMPDIR/config" XDG_DATA_HOME="$TMPDIR/data" XDG_CACHE_HOME="$TMPDIR/cache"
export GSETTINGS_BACKEND=keyfile GTK_A11Y=none LC_ALL=C.UTF-8
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$out"/{gtk-3.0,gtk-4.0,qt6ct,qt5ct}
test -f "$GTK_THEME_PACKAGE/share/themes/$GTK_THEME_NAME/gtk-3.0/gtk.css"
test -f "$ICON_PACKAGE/share/icons/$ICON_NAME/index.theme"
test -f "$ICON_PACKAGE/share/icons/$ICON_NAME/places/16/folder.svg"
# Parse the managed CSS written by Home Manager.
cp "$GTK3_CSS" "$out/gtk-3.0/gtk.css"
cp "$GTK4_CSS" "$out/gtk-4.0/gtk.css"
for version in 3 4; do
  python3 "$CHECK_CSS" "$version.0" "$out/gtk-$version.0/gtk.css"
done
run() { "$@"; }
source "$QT_PALETTE_SEED"
cp "$XDG_CONFIG_HOME/qt6ct/colors/one-dark.conf" "$out/qt6ct/one-dark.conf"
cp "$QSS_SOURCE" "$out/qt6ct/one-dark.qss"
"$CXX" -std=c++17 "$QT_RENDER_SOURCE" -o qt-render $(pkg-config --cflags --libs Qt6Widgets)
export QT_QPA_PLATFORM=offscreen
export QT_PLUGIN_PATH="${QT_PLUGIN_PATH:-}:${QT_SVG_PLUGIN_PATH:-}"
./qt-render "$QSS_SOURCE" "$out/qt6ct/rendered-controls.png"
run() { "$@"; }
source "$QT_SEED"
cp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/seed.conf"
python3 - "$PALETTE_JSON" "$out" <<'PY'
import configparser, json, pathlib, sys, tinycss2
p=json.loads(pathlib.Path(sys.argv[1]).read_text()); out=pathlib.Path(sys.argv[2])
gtk3=(out/'gtk-3.0/gtk.css').read_text(); gtk4=(out/'gtk-4.0/gtk.css').read_text()
for css in (gtk3, gtk4):
    assert '{{' not in css and '@font' not in css
    assert not [r for r in tinycss2.parse_stylesheet(css) if r.type=='error']
rules={tinycss2.serialize(r.prelude).strip(): tinycss2.serialize(r.content) for r in tinycss2.parse_stylesheet(gtk3) if r.type=='qualified-rule'}
def rule(selector):
    return next(v for k,v in rules.items() if selector in [part.strip() for part in k.split(',')])
sidebar=next(v for k,v in rules.items() if '.shortcuts-pane treeview.view:selected' in k)
assert 'inset 2px 0 '+p['blue'] in sidebar and '@selected_bg_color' in sidebar
icons=next(v for k,v in rules.items() if 'widget.view:selected' in k)
assert 'background-color: transparent' in icons and 'linear-gradient' in icons
details=next(v for k,v in rules.items() if 'treeview.view:selected' in k and 'filechooser' in k)
assert 'box-shadow: none' in details
toolbar=rule('.thunar toolbar')
assert 'min-height: 36px' in toolbar and 'padding: 3px 8px' in toolbar
menubar=rule('.thunar menubar > menuitem:hover')
assert '@selected_bg_color' in menubar
menuitem=rule('.thunar menu menuitem')
assert 'min-height: 24px' in menuitem and 'padding: 3px 8px' in menuitem
file_list=rule('.thunar .standard-view .view')
assert '-GtkTreeView-vertical-separator: 6' in file_list
assert '-GtkTreeView-horizontal-separator: 8' in file_list
sidebar_rows=rule('.thunar .shortcuts-pane treeview')
assert '-GtkTreeView-vertical-separator: 6' in sidebar_rows
assert '-GtkTreeView-horizontal-separator: 8' in sidebar_rows
assert 'font-size: 14px' in file_list and 'font-size: 14px' in sidebar_rows
headerbar=rule('headerbar')
assert 'min-height: 36px' in headerbar and 'alpha(@borders, 0.25)' in headerbar
# The compositor draws the frame, radius and floating shadow. A GTK3 CSD shadow margin
# would make the toplevel surface larger than the xdg window geometry and show
# up as square corners inside the rounded border.
decoration=rule('decoration')
assert 'box-shadow: none' in decoration and 'border-width: 0' in decoration
assert 'padding: 0' in decoration and 'margin: 0' in decoration
assert 'font-size: 14px' in rule('.thunar .path-bar button.path-bar-button')
assert 'font-size: 13px' in rule('.thunar statusbar')
assert '--sidebar-bg-color: '+p['deep'] in gtk4
assert '--window-bg-color: '+p['bg'] in gtk4
assert '--accent-color: '+p['blue'] in gtk4
qss=(out/'qt6ct/one-dark.qss').read_text()
assert '@BG@' not in qss and p['blue'] in qss
assert p['fonts']['mono'] not in qss and 'font-size: 13px' in qss
assert p['fonts']['sans'] not in qss and 'font-size: 14px' not in qss
assert 'font-weight: 500' in qss and 'font-size: 16px' in qss
assert '@CHECKMARK@' not in qss and '@CHECKMARK_DISABLED@' not in qss and '@INDETERMINATE@' not in qss
assert '@INDETERMINATE_DISABLED@' not in qss
scheme=configparser.ConfigParser(); scheme.read(out/'qt6ct/one-dark.conf')
for group in ('active_colors','inactive_colors','disabled_colors'):
    assert len(scheme['ColorScheme'][group].split(','))==22
assert [v.strip() for v in scheme['ColorScheme']['active_colors'].split(',')][12]==p['selection']
seed=configparser.ConfigParser();seed.read(out/'qt6ct/seed.conf')
assert seed['Appearance']['style']=='Fusion'
assert seed['Appearance']['icon_theme']==p['iconTheme']
assert seed['Appearance']['custom_palette']=='true'
assert seed['Appearance']['standard_dialogs']=='xdgdesktopportal'
assert seed['Interface']['stylesheets'].endswith('/qt6ct/qss/one-dark.qss')
PY
# A real Qt QSettings reader verifies list encoding after the actual activation.
cat > qt-settings.cpp <<'CPP'
#include <QCoreApplication>
#include <QSettings>
#include <QStringList>
#include <QDebug>
#include <QFont>
int main(int argc, char **argv) {
  QCoreApplication app(argc, argv);
  QSettings settings(QString::fromLocal8Bit(argv[1]), QSettings::IniFormat);
  QStringList expected;
  for (int i=2;i<argc;++i) expected << QString::fromLocal8Bit(argv[i]);
  bool fonts = settings.value("Fonts/general").toString() == QString::fromUtf8(qgetenv("EXPECTED_SANS"))
    && settings.value("Fonts/fixed").toString() == QString::fromUtf8(qgetenv("EXPECTED_MONO"));
  QFont general, fixed;
  fonts = fonts && general.fromString(settings.value("Fonts/general").toString()) && fixed.fromString(settings.value("Fonts/fixed").toString())
    && general.weight() == QFont::Normal && fixed.weight() == QFont::Normal && general.pointSizeF() == 10.5 && fixed.pointSize() == 11;
  bool lists = settings.value("Interface/stylesheets").toStringList() == expected;
  if (!fonts || !lists) qWarning() << "fonts valid:" << fonts << "stylesheets:" << settings.value("Interface/stylesheets").toStringList() << "expected:" << expected;
  return fonts && lists ? 0 : 1;
}
CPP
$CXX -std=c++17 qt-settings.cpp -o qt-settings $(pkg-config --cflags --libs Qt6Gui)
./qt-settings "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$PRODUCTION_CONFIG_HOME/qt6ct/qss/one-dark.qss"
cat > "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" <<CONF
[Appearance]
color_scheme_path=$XDG_CONFIG_HOME/qt6ct/colors/noctalia.conf
icon_theme=Papirus-Dark
style=Fusion
[Fonts]
general=Noto Sans CJK SC,11,-1,5,400,0,0,0,0,0
fixed=JetBrainsMono Nerd Font,11,-1,5,400,0,0,0,0,0
[Interface]
stylesheets="/custom/with,comma.qss", /custom/other.qss
[Unknown]
keep=untouched
CONF
source "$QT_MIGRATION"
grep -Fx 'standard_dialogs=xdgdesktopportal' "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
grep -Fx "color_scheme_path=$XDG_CONFIG_HOME/qt6ct/colors/one-dark.conf" "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
./qt-settings "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "/custom/with,comma.qss" /custom/other.qss "$XDG_CONFIG_HOME/qt6ct/qss/one-dark.qss"
grep -Fx "icon_theme=$ICON_NAME" "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
grep -Fx 'keep=untouched' "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
cp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/migrated.conf"
source "$QT_MIGRATION"
cmp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/migrated.conf"

# Migrate the exact prior-generation serialized seed (legacy weight 50).
python3 - "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" <<'PY_OLD_SEED'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
p.write_text(p.read_text().replace('Inter,10.5,-1,5,50,0,0,0,0,0', 'Inter,11,-1,5,50,0,0,0,0,0').replace('icon_theme=WhiteSur-dark', 'icon_theme=Tela-circle-dark'))
PY_OLD_SEED
source "$QT_MIGRATION"
./qt-settings "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "/custom/with,comma.qss" /custom/other.qss "$XDG_CONFIG_HOME/qt6ct/qss/one-dark.qss"
cmp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/migrated.conf"

# A GUI choice from an older generation is a managed portal field; preserve
# its neighbours while changing it on existing accounts too.
sed -i 's/^standard_dialogs=.*/standard_dialogs=default/' "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
source "$QT_MIGRATION"
cmp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/migrated.conf"

# Preserve unsupported, valid QSettings escapes instead of rewriting paths.
python3 - "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/seed.conf" <<'PY_ESCAPES'
import pathlib, re, sys
path=pathlib.Path(sys.argv[1])
text=pathlib.Path(sys.argv[2]).read_text()
text=re.sub(r"^stylesheets=.*$", lambda _: r"stylesheets=/custom/a\x20name.qss, @@myfile.qss", text, flags=re.M)
path.write_text(text)
PY_ESCAPES
cp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/escaped.conf"
source "$QT_MIGRATION"
cmp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/escaped.conf"
./qt-settings "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "/custom/a name.qss" "@myfile.qss"
# CRLF and custom GUI choices survive an actual missing-reference migration.
python3 - "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/seed.conf" <<'PY_CRLF'
import os, pathlib, re, sys
text=pathlib.Path(sys.argv[2]).read_text().replace('style=Fusion','style=UserStyle').replace('icon_theme='+os.environ['ICON_NAME'],'icon_theme=UserIcons')
text=re.sub(r"^stylesheets=.*$", 'stylesheets="/custom/with,comma.qss", /custom/other.qss', text, flags=re.M)
pathlib.Path(sys.argv[1]).write_bytes(text.replace('\n','\r\n').encode())
PY_CRLF
source "$QT_MIGRATION"
./qt-settings "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "/custom/with,comma.qss" /custom/other.qss "$XDG_CONFIG_HOME/qt6ct/qss/one-dark.qss"
python3 - "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" <<'PY_VERIFY'
import pathlib,sys
data=pathlib.Path(sys.argv[1]).read_bytes()
assert data.count(b'\r\n') == data.count(b'\n')
assert b'icon_theme=UserIcons\r\n' in data and b'style=UserStyle\r\n' in data
PY_VERIFY
cp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/crlf.conf"
source "$QT_MIGRATION"
cmp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt6ct/crlf.conf"
# Neither seed nor migration may write through a file or parent symlink.
mv "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$TMPDIR/protected.conf"
cp "$TMPDIR/protected.conf" "$TMPDIR/unchanged.conf"
ln -s "$TMPDIR/protected.conf" "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
source "$QT_SEED"
source "$QT_MIGRATION"
cmp "$TMPDIR/protected.conf" "$TMPDIR/unchanged.conf"
rm "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
mv "$TMPDIR/protected.conf" "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
mv "$XDG_CONFIG_HOME/qt6ct" "$XDG_CONFIG_HOME/qt6ct-real"
ln -s qt6ct-real "$XDG_CONFIG_HOME/qt6ct"
source "$QT_SEED"
source "$QT_MIGRATION"
cmp "$XDG_CONFIG_HOME/qt6ct-real/qt6ct.conf" "$TMPDIR/unchanged.conf"
# A missing target proves that seed itself refuses a symlinked parent.
mv "$XDG_CONFIG_HOME/qt6ct-real/qt6ct.conf" "$TMPDIR/missing-target.conf"
source "$QT_SEED"
test ! -e "$XDG_CONFIG_HOME/qt6ct-real/qt6ct.conf"
cmp "$TMPDIR/missing-target.conf" "$TMPDIR/unchanged.conf"

# qt5ct is the Qt 5 counterpart for Octave and reads the same palette file.
source "$QT5CT_SEED"
python3 - "$XDG_CONFIG_HOME/qt5ct/qt5ct.conf" "$PRODUCTION_CONFIG_HOME/qt6ct/colors/one-dark.conf" <<'PY_QT5CT'
import configparser, sys
config = configparser.ConfigParser()
config.read(sys.argv[1])
assert config["Appearance"]["style"] == "Fusion"
assert config["Appearance"]["custom_palette"] == "true"
assert config["Appearance"]["color_scheme_path"] == sys.argv[2]
assert config["Fonts"]["general"].strip('"').endswith(",10.5,-1,5,50,0,0,0,0,0")
PY_QT5CT
cp "$XDG_CONFIG_HOME/qt5ct/qt5ct.conf" "$out/qt5ct/seed.conf"
printf 'user-edited\n' > "$XDG_CONFIG_HOME/qt5ct/qt5ct.conf"
source "$QT5CT_SEED"
grep -Fx 'user-edited' "$XDG_CONFIG_HOME/qt5ct/qt5ct.conf" > "$out/qt5ct/seed-preserves-existing.txt"

# qt5ct migration repairs the Noctalia template's dangling palette path and its
# legacy icon theme; the native dialog path and GUI-owned values stay.
cat > "$XDG_CONFIG_HOME/qt5ct/qt5ct.conf" <<CONF
[Appearance]
color_scheme_path=$XDG_CONFIG_HOME/qt5ct/colors/noctalia.conf
custom_palette=true
icon_theme=Papirus-Dark
standard_dialogs=default
style=Fusion
[Fonts]
general=Noto Sans CJK SC,11,-1,5,400,0,0,0,0,0
fixed=JetBrainsMono Nerd Font,11,-1,5,400,0,0,0,0,0
CONF
source "$QT5CT_MIGRATION"
python3 - "$XDG_CONFIG_HOME/qt5ct/qt5ct.conf" "$XDG_CONFIG_HOME/qt6ct/colors/one-dark.conf" "$ICON_NAME" <<'PY_QT5CT_MIGRATE'
import configparser, sys
config = configparser.ConfigParser()
config.read(sys.argv[1])
assert config["Appearance"]["color_scheme_path"] == sys.argv[2]
assert config["Appearance"]["icon_theme"] == sys.argv[3]
assert config["Appearance"]["custom_palette"] == "true"
assert config["Appearance"]["standard_dialogs"] == "default"
assert config["Appearance"]["style"] == "Fusion"
assert config["Fonts"]["general"].strip('"').endswith(",10.5,-1,5,50,0,0,0,0,0")
assert config["Fonts"]["fixed"].strip('"').endswith(",11,-1,5,50,0,0,0,0,0")
assert "Interface" not in config
PY_QT5CT_MIGRATE
cp "$XDG_CONFIG_HOME/qt5ct/qt5ct.conf" "$out/qt5ct/migrated.conf"
source "$QT5CT_MIGRATION"
cmp "$XDG_CONFIG_HOME/qt5ct/qt5ct.conf" "$out/qt5ct/migrated.conf"
