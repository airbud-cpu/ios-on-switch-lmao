// SPDX-License-Identifier: BSD-2-Clause-Patent
#include "../../drivers/NativeSwitchBlock/SwitchSdVolumeInternal.h"
#include <stddef.h>
#include <mach/vm_prot.h>
#include <machine/machine_routines.h>

static const volatile uint8_t *switch_sd_handoff_page(void)
{
    // The one controller serializes probe and resume. ml_io_map_with_prot makes a permanent mapping.
    static vm_offset_t page;
    vm_offset_t mapped = __atomic_load_n(&page, __ATOMIC_ACQUIRE);
    if (!mapped) {
        const vm_offset_t created =
            ml_io_map_with_prot(SWITCH_SD_REFERENCE_PA, SWITCH_SD_REFERENCE_BYTES, VM_PROT_READ);
        if (!created)
            return NULL;
        vm_offset_t expected = 0;
        if (__atomic_compare_exchange_n(&page, &expected, created, 0, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE))
            mapped = created;
        else
            mapped = expected;
    }
    return (const volatile uint8_t *)mapped;
}

bool switch_sd_boot_card_cid(uint8_t cid[16])
{
    return switch_sd_handoff_cid(switch_sd_handoff_page(), cid);
}

uint64_t switch_sd_boot_card_sectors(void)
{
    struct switch_sd_reference reference;
    struct switch_sd_card card;
    const volatile uint8_t *page = switch_sd_handoff_page();
    if (!page || switch_sd_card_reference_validate(page, SWITCH_SD_REFERENCE_BYTES, 1, &reference, &card))
        return 0;
    return card.capacity_sectors;
}

int switch_sd_files_volume(switch_sd_read_sector_fn read, void *context, uint64_t root_first, uint64_t root_sectors,
                           struct switch_sd_files_slice *result)
{
    static struct switch_gpt_workspace workspace;
    return switch_sd_files_select(read, context, switch_sd_handoff_page(), root_first, root_sectors, &workspace,
                                  result);
}
