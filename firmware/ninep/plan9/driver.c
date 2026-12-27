/*
 * Prints what Plan 9's own C writes for the messages and stats the crate's tests hold: each as
 * its name, a colon and its bytes in hex, or "refused" where Plan 9's convS2M writes nothing.
 * The names and the fields are the tests' (src/lib.rs, `frames`, `lib` and `plain`): a field is
 * named here as Plan 9's Fcall names it, and there as the manual does.
 *
 * It is built with Plan 9's convS2M.c, convM2S.c, convD2M.c and convM2D.c and its fcall.h, which
 * are not in this repo: the test `the_frames_are_what_plan_9_s_own_c_writes` fetches them at the
 * commit it names, builds this with them, and compares what this prints with the tests' frames.
 * Each frame it prints, Plan 9's own reader has taken back whole (convM2S), and each stat its
 * statcheck has passed: otherwise it prints "not read back" and the comparison fails.
 */
#include <u.h>
#include <libc.h>
#include <fcall.h>
#include <stdio.h>

static uchar buf[512], copy[512], lib[128], plain[128];

static void
hex(const char *name, uchar *b, uint n)
{
	uint i;

	printf("%s: ", name);
	for(i = 0; i < n; i++)
		printf("%02x", b[i]);
	printf("\n");
}

static void
out(const char *name, Fcall *f)
{
	Fcall g;
	uint n;

	n = convS2M(f, buf, sizeof buf);
	if(n == 0){
		printf("%s: refused\n", name);
		return;
	}
	/* convM2S points its strings into the buffer it reads and moves them there: on a copy. */
	memmove(copy, buf, n);
	memset(&g, 0, sizeof g);
	if(convM2S(copy, n, &g) != n || g.type != f->type || g.tag != f->tag){
		printf("%s: not read back\n", name);
		return;
	}
	hex(name, buf, n);
}

static uint
stat(const char *name, Dir *d, uchar *b, uint nb)
{
	uint n;

	n = convD2M(d, b, nb);
	if(n <= BIT16SZ || statcheck(b, n) != 0){
		printf("%s: not read back\n", name);
		return 0;
	}
	hex(name, b, n);
	return n;
}

int
main(void)
{
	static char *letters[16] = {
		"a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
	};
	Dir d;
	Fcall f;
	uint i, n;

#define NEW(t, g) memset(&f, 0, sizeof f); f.type = (t); f.tag = (g)

	NEW(Tversion, NOTAG); f.msize = 8192; f.version = "9P2000";
	out("Tversion", &f);
	NEW(Rversion, NOTAG); f.msize = 4096; f.version = "9P2000";
	out("Rversion", &f);
	NEW(Tauth, 1); f.afid = 0x01020304; f.uname = "glenda"; f.aname = "main";
	out("Tauth", &f);
	NEW(Rauth, 1); f.aqid = (Qid){0x0102030405060708ULL, 0x11223344, 0x08};
	out("Rauth", &f);
	NEW(Rerror, 2); f.ename = "file not found";
	out("Rerror", &f);
	NEW(Tflush, 3); f.oldtag = 0x0a0b;
	out("Tflush", &f);
	NEW(Rflush, 3);
	out("Rflush", &f);
	NEW(Tattach, 4); f.fid = 0x0d0c0b0a; f.afid = NOFID; f.uname = "glenda"; f.aname = "";
	out("Tattach", &f);
	NEW(Rattach, 4); f.qid = (Qid){1, 0, 0x80};
	out("Rattach", &f);
	NEW(Twalk, 5); f.fid = 1; f.newfid = 2; f.nwname = 3;
	f.wname[0] = "usr"; f.wname[1] = "glenda"; f.wname[2] = "lib";
	out("Twalk", &f);
	NEW(Twalk, 5); f.fid = 1; f.newfid = 1; f.nwname = 0;
	out("Twalk of no names", &f);
	NEW(Twalk, 5); f.fid = 1; f.newfid = 2; f.nwname = 16;
	for(i = 0; i < 16; i++)
		f.wname[i] = letters[i];
	out("Twalk of sixteen names", &f);
	/* Fcall has room for sixteen names: the seventeenth is never looked at. */
	NEW(Twalk, 5); f.fid = 1; f.newfid = 2; f.nwname = 17;
	out("Twalk of seventeen names", &f);
	NEW(Rwalk, 5); f.nwqid = 3;
	f.wqid[0] = (Qid){0x10, 1, 0x80}; f.wqid[1] = (Qid){0x20, 2, 0x80}; f.wqid[2] = (Qid){0x30, 3, 0};
	out("Rwalk", &f);
	NEW(Rwalk, 5); f.nwqid = 0;
	out("Rwalk of no qids", &f);
	NEW(Rwalk, 5); f.nwqid = 17;
	out("Rwalk of seventeen qids", &f);
	NEW(Topen, 6); f.fid = 2; f.mode = 0x11;
	out("Topen", &f);
	NEW(Ropen, 6); f.qid = (Qid){0x99, 7, 0}; f.iounit = 8168;
	out("Ropen", &f);
	NEW(Tcreate, 7); f.fid = 2; f.name = "notes"; f.perm = 0x800001ed; f.mode = 0x02;
	out("Tcreate", &f);
	NEW(Rcreate, 7); f.qid = (Qid){0x9a, 0, 0x80}; f.iounit = 0;
	out("Rcreate", &f);
	NEW(Tread, 8); f.fid = 2; f.offset = 0x0102030405060708LL; f.count = 4096;
	out("Tread", &f);
	NEW(Rread, 8); f.count = 13; f.data = "hello, world\n";
	out("Rread", &f);
	NEW(Twrite, 9); f.fid = 2; f.offset = 13; f.count = 5; f.data = "more\n";
	out("Twrite", &f);
	NEW(Rwrite, 9); f.count = 5;
	out("Rwrite", &f);
	NEW(Tclunk, 10); f.fid = 2;
	out("Tclunk", &f);
	NEW(Rclunk, 10);
	out("Rclunk", &f);
	NEW(Tremove, 11); f.fid = 3;
	out("Tremove", &f);
	NEW(Rremove, 11);
	out("Rremove", &f);
	NEW(Tstat, 12); f.fid = 1;
	out("Tstat", &f);

	d = (Dir){0x4d, 3, {0x0a0b0c0d0e0f1011ULL, 5, 0x80}, 0x800001ed, 1000000001, 1000000002, 0,
		"lib", "glenda", "sys", "bootes"};
	n = stat("stat", &d, lib, sizeof lib);
	NEW(Rstat, 12); f.nstat = n; f.stat = lib;
	out("Rstat", &f);
	NEW(Twstat, 13); f.fid = 1; f.nstat = n; f.stat = lib;
	out("Twstat", &f);
	NEW(Rwstat, 13);
	out("Rwstat", &f);

	d = (Dir){0, 0, {0x21, 9, 0}, 0644, 7, 8, 0x0000000100000002LL, "", "", "", ""};
	stat("stat of no strings", &d, plain, sizeof plain);

	/* 106, which would be the request of an error: "illegal", by fcall.h. */
	NEW(Terror, 1);
	out("Terror", &f);
	return 0;
}
