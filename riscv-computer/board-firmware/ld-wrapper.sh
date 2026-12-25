#!/bin/sh
# Given to GCC as `-wrapper`, which then runs each of its subprograms through this. GCC's driver
# links with the linker it was built for, riscv64-elf-ld, which makes no position-independent
# executable, and OpenSBI's build links through the driver and needs one. So where the driver
# would run collect2, this runs the linker in TENTZHEN_PIE_LD with the same arguments, less the
# ones that are collect2's own or GCC's link-time-optimisation plugin's. Everything else runs as
# it is.
prog="$1"
shift
case "$prog" in
*/collect2)
	for a; do
		shift
		case "$a" in
		-fuse-ld=* | -plugin | *liblto_plugin* | -plugin-opt=*) ;;
		*) set -- "$@" "$a" ;;
		esac
	done
	exec "$TENTZHEN_PIE_LD" "$@"
	;;
*) exec "$prog" "$@" ;;
esac
