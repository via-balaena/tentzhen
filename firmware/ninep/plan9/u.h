/*
 * A stand-in for Plan 9's <u.h> and <libc.h>, with only what its four converters use
 * (convS2M.c, convM2S.c, convD2M.c and convM2D.c of sys/src/libc/9sys, and sys/include/fcall.h):
 * the integer types, nil, and Qid and Dir with the fields the converters read and write. It is
 * for driver.c, on the host. Nothing of the crate is built from it.
 */
#include <stdint.h>
#include <string.h>

typedef unsigned char uchar;
typedef unsigned short ushort;
typedef unsigned int uint;
typedef unsigned long ulong;
typedef uint32_t u32int;
typedef long long vlong;
typedef unsigned long long uvlong;

#define nil ((void*)0)

typedef struct Qid {
	uvlong path;
	ulong vers;
	uchar type;
} Qid;

typedef struct Dir {
	ushort type;
	uint dev;
	Qid qid;
	ulong mode;
	ulong atime;
	ulong mtime;
	vlong length;
	char *name;
	char *uid;
	char *gid;
	char *muid;
} Dir;

/* fcall.h declares a printer that takes one. Nothing here calls it. */
typedef struct Fmt Fmt;
