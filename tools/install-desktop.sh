#!/bin/sh
# Register the unpacked directory for the current GNOME/KDE session.
set -eu
cd "$(dirname "$0")"
base=$(pwd -P)
case $base in
    *'%'*|*'"'*|*'$'*|*'`'*|*'\'*|*'
'*) echo 'Move the application to a simpler directory before registering it.' >&2; exit 1 ;;
esac
test -x "$base/violet"
test -f "$base/violet.svg"
data=${XDG_DATA_HOME:-$HOME/.local/share}
dest="$data/applications/violet.desktop"
if [ -e "$dest" ] && ! grep -q '^X-Strelitzia-Managed=true$' "$dest"; then
    echo "Preserving existing launcher $dest" >&2
    exit 1
fi
mkdir -p "$data/applications"
temp=$(mktemp "$data/applications/.strelitzia.XXXXXX")
trap 'rm -f -- "$temp"' EXIT
cat > "$temp" <<EOF
[Desktop Entry]
Type=Application
Name=Strelitzia
GenericName=Personal editing workstation
GenericName[zh_CN]=个人编辑工作站
Comment=Read and edit documents, code and data
Comment[zh_CN]=阅读与编辑文档、代码和数据
Exec="$base/violet" %F
Icon=$base/violet.svg
Path=$base
StartupWMClass=violet
Terminal=false
Categories=Utility;TextEditor;
MimeType=text/plain;text/markdown;text/x-python;text/csv;application/json;application/pdf;application/epub+zip;application/x-fictionbook+xml;application/vnd.comicbook+zip;application/x-mobipocket-ebook;application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;application/vnd.oasis.opendocument.spreadsheet;application/vnd.ms-excel;application/vnd.apache.parquet;
Keywords=Violet;Strelitzia;SSH;Markdown;EPUB;MOBI;PDF;Excel;NumPy;Parquet;鹤望兰;
X-Strelitzia-Managed=true
EOF
chmod 644 "$temp"
mv -f -- "$temp" "$dest"
printf '%s\n' "$dest"
