# Pure deadline predicate. No filesystem, clock, process or volume actions.
param([switch]$SelfTest)
$ErrorActionPreference = 'Stop'
function Assert-R39ReviewDeadline([double]$Seconds, [switch]$Setup, [switch]$BeforeChild) {
    if ([double]::IsNaN($Seconds) -or [double]::IsInfinity($Seconds) -or $Seconds -lt 0 -or
        $Seconds -ge 1080 -or ($Setup -and $Seconds -ge 420) -or
        ($BeforeChild -and $Seconds -ge 950)) {
        throw 'Reviewed predeclared 1M fixture time budget exhausted'
    }
}
if ($SelfTest) {
    $cases = @(
        @{ seconds = 0; setup = $true; before = $false; allowed = $true },
        @{ seconds = 419.9; setup = $true; before = $false; allowed = $true },
        @{ seconds = 420; setup = $true; before = $false; allowed = $false },
        @{ seconds = 949.9; setup = $false; before = $true; allowed = $true },
        @{ seconds = 950; setup = $false; before = $true; allowed = $false },
        @{ seconds = 1079.9; setup = $false; before = $false; allowed = $true },
        @{ seconds = 1080; setup = $false; before = $false; allowed = $false },
        @{ seconds = 420; setup = $true; before = $true; allowed = $false },
        @{ seconds = -1; setup = $false; before = $false; allowed = $false },
        @{ seconds = [double]::NaN; setup = $false; before = $false; allowed = $false },
        @{ seconds = [double]::PositiveInfinity; setup = $false; before = $false; allowed = $false }
    )
    foreach ($case in $cases) {
        $allowed = $true
        try { Assert-R39ReviewDeadline $case.seconds -Setup:([bool]$case.setup) -BeforeChild:([bool]$case.before) }
        catch { $allowed = $false }
        if ($allowed -ne $case.allowed) { throw 'Fabricated review deadline qualification mismatch' }
    }
    Write-Output "R39_REVIEW_DEADLINE_CASE_COUNT=$($cases.Count)"
}
