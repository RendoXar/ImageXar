# Xar Clean Storage — ImageXar

The canonical shared rules are maintained in [RendoXar / Xar Clean Storage Standard](https://github.com/RendoXar/RendoXar/blob/main/docs/XAR-CLEAN-STORAGE.md). The following product-specific constraints remain binding.

ImageXar stores images and crop selections in memory. Only the settings JSON is intended to persist, outside the user's chosen export and original destinations.

The original-relocation preference is remembered, but defaults to disabled for new and older settings without the option. Each relocation batch requires explicit confirmation with both destinations shown. The original source is removed only after the export and archive copy have been checked. Do not edit or replace sources concurrently.

See the [shared updater safety contract](https://github.com/RendoXar/RendoXar/blob/main/docs/XAR-UPDATER-STANDARD.md) for staging, verification, rollback and cleanup. The local [updater audit](XAR-UPDATER-AUDIT.md) retains historical evidence.

Named output profiles can opt into a category subfolder below the global destination (0.8.1). Only the preference flag is persisted; the effective path is derived from the validated profile name and current global folder. Existing custom destinations are retained for when the option is off. No directory is created during editing/review; explicit conversion may create one validated child. Existing folders are reused, redirected directories rejected, and output/source protection remains unchanged. Empty category directories after failure may remain; resetting settings or deleting/renaming profiles never deletes or renames user folders.
