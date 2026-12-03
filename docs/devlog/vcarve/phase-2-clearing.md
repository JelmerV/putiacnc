# Clearing and depth increments

Clearing eligibility follows the absolute floor region and the end mill's pocket jobs. The V-bit traces the absolute floor perimeter and machines residual floor without consulting iterative offset progress. Each tool's own maximum depth increment and any smaller operation limit apply. Excessive pass counts produce an error instead of silently exceeding the limit. Consecutive cuts sharing an exact XY entry can stay down. The V-carve operation card displays the generation notes for the current toolpath.

Roughing first would remove the center of the floor before the V-bit runs and may reduce engagement in the transition into the floor. The flat cutter cannot relieve the material along the shallow slopes or in inaccessible tips. The current tool order is retained for this change, preserving setup and avoiding assuming that the V-bit can take deeper passes in areas the flat cutter has not reached.

The eight focused tests passed. Enforcing the depth increment on the old algorithm increased the decorative fixture to 21,427.87 mm cutting distance, 11,987.49 mm rapid distance, 398 plunges and 23.886 minutes. Repeating each independently generated contour at multiple depths accounts for the increase.
