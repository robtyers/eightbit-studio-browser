; Private workspace of the source-bound original BASIC and MOS. The heap
; high-water mark is exclusive. MOS ignores it before BASIC arms the mark.
BASIC_HEAP_TOP = $1670
BASIC_HEAP_ARMED = $16a2
BASIC_HEAP_MARKER = $a7
MOS_MODE_DENIED = $023f
