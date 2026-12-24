# A harmless window for the end-to-end check to operate.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
$f = New-Object System.Windows.Forms.Form
$f.Text = 'SkyShot Test Target'; $f.Size = '620,420'; $f.StartPosition = 'CenterScreen'; $f.TopMost = $true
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
$f.Add_Shown({ $f.Activate() })
[void]$f.ShowDialog()
