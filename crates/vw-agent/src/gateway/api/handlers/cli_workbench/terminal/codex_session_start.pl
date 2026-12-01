use strict;
use warnings;
use IO::Socket::UNIX;
use JSON::PP;
use Socket qw(SOCK_STREAM);

my $address = delete $ENV{SHIJU_CODEX_REPORT_SOCKET};
my $token = delete $ENV{SHIJU_CODEX_REPORT_TOKEN};
exit 0 unless defined $address && defined $token;
my $raw = "";
while (length($raw) <= 16384) {
    my $count = sysread(STDIN, my $chunk, 4096);
    exit 0 unless defined $count;
    last if $count == 0;
    $raw .= $chunk;
}
exit 0 if length($raw) > 16384;
my $event = eval { decode_json($raw) };
exit 0 unless ref($event) eq "HASH";
my %report = (credential => $token);
for my $field (qw(hook_event_name source session_id transcript_path cwd)) {
    my $value = $event->{$field};
    exit 0 unless defined $value && !ref($value);
    $report{$field} = $value;
}
my $socket = IO::Socket::UNIX->new(Type => SOCK_STREAM, Peer => $address);
exit 0 unless $socket;
alarm 4;
$socket->autoflush(1);
print $socket encode_json(\%report), "\n";
# Stay alive while the gateway verifies our kernel-supplied process identity.
sysread($socket, my $ack, 1);
