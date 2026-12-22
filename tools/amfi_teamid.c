/*
 * The AMFI stand-in's team id rule (crates/anathema-xboot/src/boot_data.rs, write_amfi_team_id_rule): a signature that
 * has no CMS signature (ad hoc, or linker-signed) keeps no team id.
 *
 * The kernel stores, for every accepted signature that is not platform code, the team id string the program wrote into
 * its own CodeDirectory, and csops CS_OPS_TEAMID / SecTaskCopyTeamIdentifier hand it out. On a Mac that string is only
 * believed when a CMS chain whose leaf certificate carries the same team id signs the CodeDirectory; ad-hoc code with a
 * team id is refused, or runs without CS_SIGNED, so asking for its team id gives ENOENT (sec-cleanroom spec 12, 1.2).
 * Our stand-in verifies no CMS at all, so without this an ad-hoc program could name any developer's team id and be
 * believed by everything that reads it from the kernel.
 *
 * Where: interface slot 0x1a8 (OSEntitlements adjustContextWithoutMonitor), which _ubc_cs_blob_add calls with the blob
 * it is building just before it reads the team id out of the blob's CodeDirectory (xnu-12377 ubc_subr.c,
 * accelerate_entitlement_queries, then csblob_parse_teamid). Clearing the blob's team id field here would be undone by
 * that read, so the rule clears teamOffset in the kernel's own copy of the CodeDirectory: the read then finds none, as
 * it does for any CodeDirectory without one. The cdhash was computed before and stays as it is; the hash slots are not
 * touched, so page validation is unchanged.
 *
 * Not touched: platform code (the kernel already keeps no team id for it), and any signature with a CMS blob of
 * content: a Developer ID program keeps the team id it names, and csops hands it out only when AnathemaAMFI verified
 * its chain (CS_SIGNED, kext/AnathemaAMFI/devid.c).
 * Whatever this cannot read (a superblob or CodeDirectory not of the expected shape) is left alone too.
 *
 * Then it hands on to the slot's previous function (the validation category setter), whose answer it returns.
 * Built by tools/mkamfi.sh (NAME=amfi_teamid) into one position-independent blob: a header with the entry offset and the
 * offset of `syms`, which the loader fills with this kernel's addresses (TEAMID_SYMS).
 */
typedef unsigned long u64;
typedef unsigned int u32;
typedef unsigned char u8;

struct syms {
	int (*csblob_get_platform_binary)(const void *blob);
	u8 *(*csblob_get_addr)(const void *blob);
	u64 (*csblob_get_size)(const void *blob);
	u8 *(*csblob_get_code_directory)(const void *blob);
	int (*next)(void *ents, void *blob);
};
#ifdef ANX_HOST
struct syms syms;
#else
/* volatile: the loader writes them after the build, so the compiler must not fold the zeros */
__attribute__((section(".data"), used)) static volatile struct syms syms = { 0 };
#endif
#define K(f) (*(__typeof__(syms.f) *)&syms.f)

/* xnu osfmk/kern/cs_blobs.h */
#define CSMAGIC_EMBEDDED_SIGNATURE 0xfade0cc0u
#define CSMAGIC_CODEDIRECTORY 0xfade0c02u
#define CSMAGIC_BLOBWRAPPER 0xfade0b01u
#define CSSLOT_SIGNATURESLOT 0x10000u
#define CS_SUPPORTSTEAMID 0x20200u
#define CD_TEAM_OFFSET 0x30 /* teamOffset in CS_CodeDirectory */
#define CSB_VALIDATION_CATEGORY 0xe0 /* struct cs_blob, as the loader's category setter writes it */

static u32 be32(const u8 *p)
{
	return (u32)p[0] << 24 | (u32)p[1] << 16 | (u32)p[2] << 8 | p[3];
}

/* 1: the superblob of len bytes at sb holds a CMS blob of content; 0: it has none (an ad-hoc signature has the slot with an
 * empty wrapper, a linker-signed one has no slot); -1: not the shape the kernel accepts, so nothing is decided */
static int has_cms(const u8 *sb, u64 len)
{
	u64 count = be32(sb + 8);
	if (count > (len - 12) / 8)
		return -1;
	for (u64 i = 0; i < count; i++) {
		const u8 *e = sb + 12 + i * 8;
		if (be32(e) != CSSLOT_SIGNATURESLOT)
			continue;
		u64 off = be32(e + 4);
		if (off > len - 8 || be32(sb + off) != CSMAGIC_BLOBWRAPPER || be32(sb + off + 4) > len - off)
			return -1;
		return be32(sb + off + 4) > 8;
	}
	return 0;
}

/* Clears the team id of the CodeDirectory `cd` inside the superblob at sb (n bytes of it readable) when no CMS backs
 * it. 1 if it did. */
__attribute__((used)) int anx_drop_unbacked_team_id(const u8 *sb, u64 n, u8 *cd)
{
	if (!sb || !cd || n < 12 || be32(sb) != CSMAGIC_EMBEDDED_SIGNATURE)
		return 0;
	u64 len = be32(sb + 4);
	if (len < 12 || len > n || has_cms(sb, len) != 0 || cd < sb || (u64)(cd - sb) > len)
		return 0;
	u64 room = len - (u64)(cd - sb);
	if (room < CD_TEAM_OFFSET + 4 || be32(cd) != CSMAGIC_CODEDIRECTORY || be32(cd + 4) > room ||
	    be32(cd + 4) < CD_TEAM_OFFSET + 4 || be32(cd + 8) < CS_SUPPORTSTEAMID)
		return 0;
	u32 team = be32(cd + CD_TEAM_OFFSET);
	if (team == 0 || team >= be32(cd + 4))
		return 0;
	cd[CD_TEAM_OFFSET] = cd[CD_TEAM_OFFSET + 1] = cd[CD_TEAM_OFFSET + 2] = cd[CD_TEAM_OFFSET + 3] = 0;
	return 1;
}

/* slot 0x1a8: (entitlements object, the cs_blob being built) */
__attribute__((used)) int amfi_adjust_context(void *ents, void *blob)
{
	if (blob && !K(csblob_get_platform_binary)(blob)) {
		anx_drop_unbacked_team_id(K(csblob_get_addr)(blob), K(csblob_get_size)(blob),
					  K(csblob_get_code_directory)(blob));
		/* a category AnathemaAMFI's vnode_check_signature already gave (Developer ID 6, App Store 4, for a CMS chain
		 * it verified) stays: the setter only fills one in where none is, as AMFI sets the amfid one only while the
		 * category is still 0 (spec 12, 2) */
		if (*(volatile u32 *)((u8 *)blob + CSB_VALIDATION_CATEGORY))
			return 0;
	}
	return K(next)(ents, blob);
}

#ifndef ANX_HOST
__asm__(".section .head,\"a\",@progbits\n"
	"start:\n"
	".long amfi_adjust_context - start, syms - start\n"
	".text\n");
#endif
