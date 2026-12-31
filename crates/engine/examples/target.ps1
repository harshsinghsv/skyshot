# A harmless window for the end-to-end check to operate.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
$f = New-Object System.Windows.Forms.Form
$f.Text = $(if ($env:TARGET_TITLE) { $env:TARGET_TITLE } else { 'SkyShot Test Target' }); $f.Size = '620,420'; $f.StartPosition = 'CenterScreen'; $f.TopMost = $true
$l = New-Object System.Windows.Forms.Label; $l.Text = 'Name'; $l.Location = '20,20'; $f.Controls.Add($l)
$t = New-Object System.Windows.Forms.TextBox; $t.Location = '20,50'; $t.Width = 540; $t.Multiline = $true; $t.Height = 120; $t.AccessibleName = 'Name'; $f.Controls.Add($t)
$p = New-Object System.Windows.Forms.TextBox; $p.Location = '20,190'; $p.Width = 250; $p.UseSystemPasswordChar = $true; $p.AccessibleName = 'Secret'; $f.Controls.Add($p)
$s = New-Object System.Windows.Forms.Label; $s.Location = '20,300'; $s.Width = 540; $s.Text = 'Status: idle'; $f.Controls.Add($s)
$i = 0
foreach ($n in 'Greet', 'Delete', 'Nothing') {
  $b = New-Object System.Windows.Forms.Button; $b.Text = $n; $b.Size = '120,40'; $b.Location = New-Object System.Drawing.Point((20 + 140 * $i), 240)
  $b.Add_Click({ if ($this.Text -ne 'Nothing') { $s.Text = "Status: $($this.Text) $($t.Text)"; $f.Text = "SkyShot Test Target - $($this.Text)" } })
  $f.Controls.Add($b); $i++
}
# "Nothing" gets another name a moment later, which can be read but not seen.
$q = New-Object System.Windows.Forms.Timer; $q.Interval = 400
$q.Add_Tick({ $q.Stop(); $b.AccessibleName = 'Late sign' })
$b.Add_Click({ $q.Start() })
# "More" brings up a field and a button a moment later, like a dialog that takes time to open.
$c = New-Object System.Windows.Forms.TextBox; $c.Location = '20,340'; $c.Width = 250; $c.AccessibleName = 'City'
$v = New-Object System.Windows.Forms.Button; $v.Text = 'Save'; $v.Size = '120,30'; $v.Location = '300,335'
$v.Add_Click({ $s.Text = "Status: Saved $($c.Text)" })
$k = New-Object System.Windows.Forms.Timer; $k.Interval = 300
$k.Add_Tick({ $k.Stop(); $f.Controls.Add($c); $f.Controls.Add($v) })
$m = New-Object System.Windows.Forms.Button; $m.Text = 'More'; $m.Size = '120,40'; $m.Location = '440,240'
$m.Add_Click({ $f.Controls.Remove($c); $f.Controls.Remove($v); $c.Text = ''; $s.Text = 'Status: opening'; $k.Start() })
$f.Controls.Add($m)
$f.Add_Shown({ $f.Activate() })
[void]$f.ShowDialog()
