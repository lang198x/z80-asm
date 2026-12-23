- **SjASMPlus's `SAVESNA` is read,** as a new `FileCommand::Snapshot`. A comma
  with no start address after it is an error, where SjASMPlus writes no file
  and says nothing.
- **`Runner::open_device` says which device a SjASMPlus program has open,** and
  its RAMTOP. SjASMPlus opens a device named in capitals again as it was left,
  and makes one named in small letters afresh.
