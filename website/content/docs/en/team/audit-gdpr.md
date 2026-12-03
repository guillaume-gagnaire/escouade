# The audit and the GDPR

Turning on the team’s audit means monitoring what its members do: who answers for it, the record of processing to copy, how to inform the members and the works council, how long to keep it, and the IP addresses.

## Who answers for it

The team hosts its server, chooses to turn the audit on, to send it to its SIEM, and how long it keeps it: the organization that installs it is the **controller** of that processing. Escouade’s publisher receives nothing of it, and its own record does not change: a team’s audit never goes through it.

What the audit says of the members (a member and their devices, their sign-in times, their IP addresses, the tickets they claim, what they allow their agents) is personal data. Following it is a monitoring of employees’ activity: it needs a written purpose, a legal basis, prior information of each member and, in France, the information and consultation of the works council (CSE) before it is turned on.

> [!NOTE]
> This page gives a template, not legal advice. Have the record reviewed by your data protection officer, or by the person who keeps your organization’s record.

## What Escouade keeps, and what it does not

- **Escouade keeps only its sending buffer**: events wait on the emitter’s disk until the SIEM has received them, 7 days or 1 GiB at most. Beyond that, the oldest are dropped, and an `audit.dropped` event says so.
- **The retention is the SIEM’s**, which the team sets.
- **What never goes out**: the content of tickets, spec, decisions, documents and memory; secrets (tokens, keys, recovery words); the text of conversations, prompts, answers and outputs; code and file names; the harness accounts; the text of an allowed command (only its program and a fingerprint). `escouade-audit never` prints the list.
- **No measure of work**: neither agent turns, nor reads, nor the volume of work go out. The purpose is security, and the record must say so.

## The record of processing

To copy into your organization’s record (article 30 of the GDPR), replacing what is between brackets.

| Heading | Content |
|---|---|
| Name of the processing | Audit log of the Escouade team server |
| Controller | [The organization, its address, its representative; the contact of its data protection officer] |
| Purpose | The security of the team server and of the team’s projects: detecting abuse and intrusions, checking the rights given (members, devices, roles, enforced settings, circuit breaker, plugins, permissions given to agents), investigating after an incident. Not the measure of the members’ activity or performance. |
| Legal basis | The organization’s legitimate interest in securing its tools and data (article 6.1.f of the GDPR). |
| Data subjects | The members of the Escouade team [and its guests], and the devices they enroll. |
| Data | The member’s ID and name, the ID and kind of their devices, their role; the date and time of each event; the IP address of the devices that reach the server [whole / truncated / none: the `--audit-ip` setting]; the events of Escouade’s closed list: arrivals and departures, devices, sessions opened or refused, enforced settings and their signers, the circuit breaker, the private store, ticket claims and handoffs (by their key), approvals, permissions given to agents (the tool, the program and the fingerprint of the command), installed plugins. Never the content of tickets, documents, conversations or code, nor secrets. |
| Recipients | [The security team or the CISO], the team’s administrators. |
| Processors | [The SIEM’s publisher, if it hosts it; the host of the team server and of the SIEM]. |
| Transfers outside the EU | [None / depending on the SIEM and its hosting: the country, and the safeguard (adequacy decision, standard clauses)]. |
| Retention | [6 months to 1 year] in the SIEM, then deletion; Escouade’s sending buffer, 7 days at most. Longer only on a written obligation. |
| Security | Events are signed and chained by their emitter, and cross-checked between the server and the audit machine; syslog over TLS; no encrypted content of the team and no secret goes out; [the access rights to the SIEM, its own logging]. |
| Information of the data subjects | Each member sees in the app that the audit is on, who turned it on, and what goes out; [the notice given to members, the date the works council was informed]. |
| Exercise of rights | Through [the contact]: the team looks up the member’s ID in the SIEM. The right to erasure yields to the security purpose for the retention period (article 17.3 of the GDPR). |

## Inform the members and the works council

- **Each member**, before the audit is turned on: what is monitored, why, who reads it, for how long, and how to exercise their rights. Escouade shows it in the app too: turning the audit on writes “the audit is on” in the team’s journal, and each member sees in Settings › Team › Audit who turned it on and the list of events that go out; in the settings of each project of the team, what leaves their computer.
- **The works council (CSE)**, in France: a system that makes it possible to monitor employees’ activity must be brought to its information and consultation before it is put in place (article L. 2312-38 of the French Labor Code). Give it the record above, the list of events (`escouade-audit events`) and the list of what never goes out (`escouade-audit never`).
- **A notice** for members can take the purpose, the data, the recipients, the retention and the contact from the record.

## The retention

Escouade recommends **6 months to 1 year** for security logs, in the SIEM, as the CNIL (the French data protection authority) recommends for logging (its recommendation of October 14, 2021). Longer only on a written obligation (a regulation of your sector, an ongoing investigation). Set it in the SIEM: a Splunk index (`frozenTimePeriodInSecs`), an Elastic lifecycle policy, the retention of the Log Analytics table, that of the Datadog index.

## IP addresses

By default, the team server writes the whole IP address of the devices that reach it: it is the most useful data for a SIEM (an unexpected country, an address known for attacks), and the most personal. `--audit-ip` sets it:

- `full` (by default): the whole address;
- `truncated`: a /24 in IPv4, a /48 in IPv6; the country and the operator remain, the person less so;
- `off`: no address.

Write this choice in the “Data” heading of the record. Behind a proxy, `--trust-proxy` makes the server take the client’s address rather than the proxy’s.
