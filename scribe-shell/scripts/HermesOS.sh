#!/bin/sh
# Name: Hermes OS
# Author: Hermes
# DontUseFBInk

LOG="/mnt/us/hermes-shell/hermes-shell.log"
mkdir -p /mnt/us/hermes-shell

{
    echo "=== Hermes OS launch $(date) ==="

    # Stop any orphaned/background hermes-shell so this launch cleanly takes over the display
    killall -9 hermes-shell 2>/dev/null || true
    sleep 1

    # Clear stale tmp files so /var/tmp never fills up
    rm -f /var/tmp/hermes-shell /var/tmp/koreader-fb.dump /var/tmp/koreader.sh /var/tmp/fbink /tmp/rf.png

    # Ensure Wi-Fi is up
    lipc-set-prop com.lab126.cmd wirelessEnable 1 2>/dev/null || true

    # Auto-start Tailscale if installed
    if [ -x /mnt/us/koreader/plugins/tailscale.koplugin/tsctl.sh ] || [ -f /mnt/us/koreader/plugins/tailscale.koplugin/tsctl.sh ]; then
        sh /mnt/us/koreader/plugins/tailscale.koplugin/tsctl.sh start >/dev/null 2>&1 &
    fi

    # Open firewall for SSH (:2222) and remote screenshot/control (:8799)
    for PORT in 2222 8799; do
        iptables -C INPUT -p tcp --dport "$PORT" -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT 2>/dev/null || \
            iptables -A INPUT -p tcp --dport "$PORT" -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT 2>/dev/null || true
        iptables -C OUTPUT -p tcp --sport "$PORT" -m conntrack --ctstate ESTABLISHED -j ACCEPT 2>/dev/null || \
            iptables -A OUTPUT -p tcp --sport "$PORT" -m conntrack --ctstate ESTABLISHED -j ACCEPT 2>/dev/null || true
    done

    # Auto-start KOReader's Dropbear SSH on :2222 (key auth from /mnt/us/koreader/settings/SSH)
    if [ -f /mnt/us/koreader/dropbear ] && ! pgrep -f "dropbear.*2222" >/dev/null 2>&1; then
        (cd /mnt/us/koreader && LD_LIBRARY_PATH=/mnt/us/koreader/libs ./dropbear -E -R -p 2222 -P /tmp/dropbear_koreader.pid -s) >/dev/null 2>&1 &
    fi

    # Copy binary + fbink fallback into /var/tmp (since /mnt/us is mounted noexec)
    cp -pf /mnt/us/hermes-shell/hermes-shell /var/tmp/hermes-shell
    chmod 755 /var/tmp/hermes-shell
    if [ -f /mnt/us/koreader/fbink ]; then
        cp -pf /mnt/us/koreader/fbink /var/tmp/fbink
        chmod 755 /var/tmp/fbink
    fi

    # Pause Amazon UI cleanly while Hermes OS owns the framebuffer
    lipc-set-prop com.lab126.pillow disableEnablePillow disable 2>/dev/null || true
    killall -STOP awesome 2>/dev/null || true
    killall -STOP volumd 2>/dev/null || true

    RC=42
    while true; do
        /var/tmp/hermes-shell --config /mnt/us/hermes-shell/config.json
        RC=$?
        echo "hermes-shell exited with code $RC"
        if [ "$RC" -eq 42 ]; then
            # User tapped "Read Books (Open KOReader)"
            killall -CONT volumd 2>/dev/null || true
            killall -CONT awesome 2>/dev/null || true
            lipc-set-prop com.lab126.pillow disableEnablePillow enable 2>/dev/null || true
            sh /mnt/us/koreader/koreader.sh --asap
            # Returned from KOReader -> re-pause Amazon UI and re-enter Hermes OS
            lipc-set-prop com.lab126.pillow disableEnablePillow disable 2>/dev/null || true
            killall -STOP awesome 2>/dev/null || true
            killall -STOP volumd 2>/dev/null || true
        else
            break
        fi
    done

    # Cleanly restore Amazon Kindle framework on exit
    killall -CONT volumd 2>/dev/null || true
    killall -CONT awesome 2>/dev/null || true
    lipc-set-prop com.lab126.pillow disableEnablePillow enable 2>/dev/null || true
    rm -f /var/tmp/hermes-shell
} >> "$LOG" 2>&1
