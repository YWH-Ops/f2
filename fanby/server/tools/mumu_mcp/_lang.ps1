param(
    [Parameter(Mandatory=$true)][string]$Pattern,
    [string]$File = "e:\f2\fanby\_peek\langcn_sm.dis"
)
$lines = Get-Content $File
for ($i = 1; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match 'initprop\s+"(.+)"') {
        $key = $Matches[1]
        if ($key -match $Pattern) {
            $val = $lines[$i-1] -replace '^.*?string\s+', ''
            Write-Output ("{0} = {1}" -f $key, $val)
        }
    }
}
