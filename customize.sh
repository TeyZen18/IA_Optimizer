#!/system/bin/sh
# IA Optimizer - customize.sh : se ejecuta al flashear el modulo (Magisk/KernelSU/APatch)
# APatch expone MODPATH; si no, usamos el directorio del script.
MODPATH="${MODPATH:-${0%/*}}"
BIN="$MODPATH/bin/iaopt"
APK="$MODPATH/system/app/IAOptimizer/IAOptimizer.apk"
PROP="$MODPATH/module.prop"

ui_print " "
ui_print "  ╻ ╻┏━┓   ┏━┓┏━┓┏┳┓┏━┓┏━┓┏━╸┏━┓╻ ╻"
ui_print "  ┣┳┫┣┳┛   ┃ ┃┣━┫┃┃┃┣┳┛┣━┫┃  ┣┳┛┗┳┛"
ui_print "  ╹╹╹╹╹    ┗━┛╹ ╹╹ ╹╹╹╸╹ ╹┗━╸╹╹╸ ╹ "
ui_print "  Adaptive optimizer by TeyZen"
ui_print " "

# Algunos gestores ejecutan este script antes de terminar de extraer; esperar
# brevemente para no avisar con archivos que todavia no estan copiados.
i=0
while [ $i -lt 15 ]; do
  [ -f "$BIN" ] && [ -f "$APK" ] && break
  sleep 1
  i=$((i+1))
done

if [ -f "$BIN" ]; then
  chmod 0755 "$BIN" 2>/dev/null
  ui_print "- Binario nativo listo: bin/iaopt"
else
  ui_print "! No se encontro bin/iaopt en $BIN"
fi

# Solo arm64 por ahora
ARCH="$(getprop ro.product.cpu.abi)"
case "$ARCH" in
  arm64-v8a) ui_print "- Arquitectura: $ARCH" ;;
  *) ui_print "! ABI no soportada: $ARCH (se requiere arm64-v8a)" ;;
esac

# Intento de instalacion inmediata (el gestor tiene root); si no, se instala al reiniciar.
# Patron de aZenith: instalacion con tiempo maximo y reintento por `cmd package`.
if [ -f "$APK" ]; then
  ui_print "- APK companion incluida en system/app/IAOptimizer (app de sistema)"
  TMP_APK=/data/local/tmp/IAOptimizer_install.apk
  cp "$APK" "$TMP_APK" 2>/dev/null
  chmod 0644 "$TMP_APK" 2>/dev/null
  OUT=$(pm install -r -d --user 0 "$TMP_APK" 2>&1)
  echo "$OUT" | grep -iq "Success" || OUT=$(cmd package install -r -d --user 0 "$TMP_APK" 2>&1)
  rm -f "$TMP_APK"
  if echo "$OUT" | grep -iq "Success"; then
    ui_print "- App IA Optimizer instalada"
  else
    ui_print "- La app IA Optimizer se instalara tras reiniciar"
  fi
else
  ui_print "! No se encontro la APK companion en el modulo: $APK"
fi

ui_print "- Abre la app IA Optimizer o pulsa Accion en el modulo"
ui_print " "
