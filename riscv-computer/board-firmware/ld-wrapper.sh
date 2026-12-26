#!/bin/sh
# Given to GCC as `-wrapper`, which then runs each of its subprograms through this. GCC's driver
# links with the linker it was built for, riscv64-elf-ld, which makes no position-independent
# executable, and OpenSBI's build links through the driver and needs one. So where the driver
# would run collect2, this runs the linker in TENTZHEN_PIE_LD with the same arguments, less
# `-fuse-ld=`, which is collect2's own, and the ones that name GCC's link-time-optimisation
# plugin and its options: `-plugin` with the argument after it, and each `-plugin-opt=`. A link
# with link-time optimisation itself (`-flto`) is not provided for: OpenSBI's has none.
# Everything else runs as it is.
prog="$1"
shift
case "$prog" in
*/collect2)
	plugin=
	for a; do
		shift
		if [ -n "$plugin" ]; then
			plugin=
			continue
		fi
		case "$a" in
		-plugin) plugin=1 ;;
		-fuse-ld=* | -plugin-opt=*) ;;
		*) set -- "$@" "$a" ;;
		esac
	done
	exec "$TENTZHEN_PIE_LD" "$@"
	;;
*) exec "$prog" "$@" ;;
esac
