#!/bin/sh
# Le banc local et les deux tâches natives de CI consomment les mêmes preuves.
# Ne renvoyer les cinq lignes qu’après relecture du fichier et de l’image.
set -eu
layers=11
profile=
if [ "$#" = 8 ] && [ "$1" = --sonde ]; then
  shift
  layers=4
  profile=--sonde
fi
[ "$#" = 7 ] || exit 2
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
proof=$(node scripts/inventory.mjs ${profile:+"$profile"} "$@")
test -s "$7" && test -f "$7" && test ! -L "$7" || exit 1
image=$(node scripts/evidence.mjs image ${profile:+"$profile"} "$1" "$2" "$3" "$4" "$5" "$6")
test -s "$7" && test -f "$7" && test ! -L "$7" || exit 1
sum=$(shasum -a 256 < "$7")
test -s "$7" && test -f "$7" && test ! -L "$7" || exit 1
test "$proof" = "$image
sbom=sha256:${sum%% *}"
printf '%s\n' "$proof" | LC_ALL=C awk -v layers="$layers" '
  function valid(line) { return length(line)==71 && line ~ /^sha256:[0-9a-f]+$/ }
  NR==1 && /^id=/ && valid(substr($0,4)) { passed++ }
  NR==2 && /^config=/ && valid(substr($0,8)) { passed++ }
  NR==3 && $0=="layers=" layers { passed++ }
  NR==4 && /^binary_layer=/ && valid(substr($0,14)) { passed++ }
  NR==5 && /^sbom=/ && valid(substr($0,6)) { passed++ }
  END { if (NR!=5 || passed!=5) exit 1 }
'
printf '%s\n' "$proof"
