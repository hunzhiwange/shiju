#!/bin/sh
exec "${0%/*}/python" -IB -c 'from hermes_cli.main import main; raise SystemExit(main())' "$@"
