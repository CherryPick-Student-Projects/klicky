#!/bin/sh
case "$*" in
    'status --json')
        printf '%s\n' '{"schema_version":1,"running":true,"process_exists":true,"paused":false,"sound_pack":"oreo","volume":0.5,"packs":["oreo"],"autostart":false}'
        ;;
    'audio status')
        printf '%s\n' 'audio-query-failed' >&2
        exit 1
        ;;
    *) exit 2 ;;
esac
