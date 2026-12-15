# Xar Clean Storage — ImageXar

The canonical shared rules are maintained in [RendoXar / Xar Clean Storage Standard](https://github.com/RendoXar/RendoXar/blob/main/docs/XAR-CLEAN-STORAGE.md). The following product-specific constraints remain binding.

ImageXar stores images and crop selections in memory. Only the settings JSON is intended to persist, outside the user's chosen export and original destinations.

The original-relocation preference is remembered, but defaults to disabled for new and older settings without the option. Each relocation batch requires explicit confirmation with both destinations shown. The original source is removed only after the export and archive copy have been checked. Do not edit or replace sources concurrently.

See the [shared updater safety contract](https://github.com/RendoXar/RendoXar/blob/main/docs/XAR-UPDATER-STANDARD.md) for staging, verification, rollback and cleanup. The local [updater audit](XAR-UPDATER-AUDIT.md) retains historical evidence.
