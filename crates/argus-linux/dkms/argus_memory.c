// SPDX-License-Identifier: GPL-2.0-only
// Capture fixed DDR4 timing fields once. No userspace register or bus requests.
#include <linux/acpi.h>
#include <linux/dmi.h>
#include <linux/module.h>
#include <linux/sysfs.h>
#include <asm/amd_nb.h>
#include <asm/processor.h>

static struct kobject *snapshot;
static char timings[128];
static char profiles[4 * 1028];

static ssize_t umc_show(struct kobject *k, struct kobj_attribute *a, char *buf)
{
	return sysfs_emit(buf, "%s", timings);
}

static ssize_t spd_show(struct kobject *k, struct kobj_attribute *a, char *buf)
{
	return sysfs_emit(buf, "%s", profiles);
}

static struct kobj_attribute umc_attr = __ATTR_RO(umc);
static struct kobj_attribute spd_attr = __ATTR_RO(spd);
static struct attribute *attrs[] = { &umc_attr.attr, &spd_attr.attr, NULL };
static const struct attribute_group group = { .attrs = attrs };

static void capture_umc(void)
{
	int i, pos = 0;

	for (i = 0; i < 2; i++) {
		u32 base = i << 20, state, a, b;

		if (amd_smn_read(0, base | 0x50df0, &state) || (state & BIT(19)))
			continue;
		if (amd_smn_read(0, base | 0x50204, &a) ||
		    amd_smn_read(0, base | 0x50208, &b))
			continue;
		pos += scnprintf(timings + pos, sizeof(timings) - pos,
				 "%d %u %u\n", i, a, b);
	}
}

// F22c's SMBF selects the volatile DDR4 page using Arg0, not Arg1.
// This never programs EEPROM data. Always restore page zero before unlocking.
static bool page_select(acpi_handle dev, u8 page)
{
	union acpi_object args[2] = {
		{ .integer = { ACPI_TYPE_INTEGER, page } },
		{ .integer = { ACPI_TYPE_INTEGER, 0 } }
	};
	struct acpi_object_list list = { 2, args };

	return ACPI_SUCCESS(acpi_evaluate_object(dev, "SMBF", &list, NULL));
}

static int read_byte(acpi_handle dev, u8 addr, u8 offset)
{
	union acpi_object args[2] = {
		{ .integer = { ACPI_TYPE_INTEGER, addr } },
		{ .integer = { ACPI_TYPE_INTEGER, offset } }
	};
	struct acpi_object_list list = { 2, args };
	unsigned long long result;

	if (ACPI_FAILURE(acpi_evaluate_integer(dev, "SMB3", &list, &result)) ||
	    result > 255)
		return -EIO;
	return result;
}

static bool capture_slot(acpi_handle dev, u8 addr, u8 *data)
{
	int i, val;
	bool ok = false;

	if (ACPI_FAILURE(acpi_acquire_mutex(dev, "SME0", 500)))
		return false;
	if (!page_select(dev, 0) || read_byte(dev, addr, 2) != 12)
		goto out;
	for (i = 0; i < 128; i++) {
		val = read_byte(dev, addr, i);
		if (val < 0)
			goto out;
		data[i] = val;
	}
	if (!page_select(dev, 1))
		goto out;
	// Skip serial numbers, manufacturer-specific data and unused fields.
	for (i = 329; i < 487; i++) {
		if (i >= 349 && i < 384)
			continue;
		val = read_byte(dev, addr, i - 256);
		if (val < 0)
			goto out;
		data[i] = val;
	}
	ok = data[329] >= 0x20 && data[329] < 0x7f;
out:
	if (!page_select(dev, 0))
		ok = false;
	acpi_release_mutex(dev, "SME0");
	return ok;
}

static void capture_spd(void)
{
	acpi_handle dev;
	int i, pos = 0;

	if (!dmi_match(DMI_BOARD_NAME, "B550I AORUS PRO AX") ||
	    !dmi_match(DMI_BIOS_VERSION, "F22c") ||
	    ACPI_FAILURE(acpi_get_handle(NULL, "\\GSA1", &dev)))
		return;
	// Firmware PFMH lists exactly these four slot addresses.
	for (i = 0; i < 4; i++) {
		u8 data[487] = {};

		if (!capture_slot(dev, 0xa0 + i * 2, data))
			continue;
		bin2hex(profiles + pos, data, sizeof(data));
		pos += sizeof(data) * 2;
		profiles[pos++] = '\n';
	}
}

static int __init argus_init(void)
{
	int ret;

	if (boot_cpu_data.x86_vendor != X86_VENDOR_AMD ||
	    boot_cpu_data.x86 != 0x19 || boot_cpu_data.x86_model != 0x21)
		return -ENODEV;
	capture_umc();
	capture_spd();
	if (!timings[0] && !profiles[0])
		return -ENODATA;
	snapshot = kobject_create_and_add("argus_memory", kernel_kobj);
	if (!snapshot)
		return -ENOMEM;
	ret = sysfs_create_group(snapshot, &group);
	if (ret)
		kobject_put(snapshot);
	return ret;
}

static void __exit argus_exit(void)
{
	sysfs_remove_group(snapshot, &group);
	kobject_put(snapshot);
}
module_init(argus_init);
module_exit(argus_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Read-only DDR4 timing snapshot for AMD Family 19h Model 21h");
