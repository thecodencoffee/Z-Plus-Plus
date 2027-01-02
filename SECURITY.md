# Security Policy

## 1. Security Commitment

The Hydrogen project considers security an integral part of language design, compiler engineering, native runtime development, and software distribution.

Security considerations extend throughout the compilation pipeline, from source ingestion and lexical analysis to semantic validation, intermediate representation, LLVM code generation, native linking, and runtime execution.

The project aims to maintain the integrity of compiled programs, preserve defined language semantics, prevent unintended execution behavior, and address vulnerabilities affecting the confidentiality, integrity, or availability of systems using Hydrogen.

Security assurances are limited to implemented and verifiable capabilities. Experimental functionality must not be interpreted as having received production security certification.

## 2. Security Maintenance and Release Policy

Hydrogen is currently maintained as an actively developed alpha-stage programming language.

Security maintenance is directed toward the current development branch and the latest actively maintained release, presently `0.2.0-alpha.1`.

Security corrections may be introduced through development commits, subsequent alpha releases, or dedicated maintenance releases when appropriate.

The project does not currently provide a long-term support release channel, guaranteed maintenance periods, or independent security backports for historical versions.

Users running historical revisions are encouraged to migrate to a maintained revision when security corrections become available.

Unofficial distributions, independently modified builds, and third-party forks are outside the project's direct maintenance responsibility.

## 3. Vulnerability Scope

Security reports are accepted for components maintained within the official Hydrogen repository, including:

- Compiler frontend, lexer, parser, semantic analysis, and module resolution.
- Mathematical evaluation and exact arithmetic implementations.
- Intermediate representations, ownership lowering, and LLVM code generation.
- Native runtime, internal ABI, value ownership, and memory management.
- Standard library operations and filesystem interfaces.
- Command-line tools, native compilation, and executable generation.
- SwiftAPI request processing, routing, middleware, dependency management, and lifecycle execution.
- SwiftAPI database integration, streaming operations, and generated HTTP clients.
- SwiftUI rendering, browser assets, forms, reactive state, and event processing.
- Language server protocol implementation and official Visual Studio Code integration.
- Installation, upgrade, uninstallation, packaging, and release infrastructure.
- Official repository automation and software supply-chain configuration.

Vulnerabilities in third-party dependencies are relevant where their behavior creates a demonstrable security impact within the Hydrogen toolchain or its supported runtime configurations.

## 4. Compiler and Runtime Security Boundaries

Hydrogen compiles programmer-defined source into native machine code through LLVM and executes applications using its native runtime.

The toolchain is not a security sandbox.

Compiled applications execute with the operating-system privileges available to their processes. Hydrogen does not currently provide unrestricted containment of untrusted programs, filesystem isolation, privilege separation, or comprehensive resource isolation.

Applications may perform filesystem operations and other effects through supported runtime capabilities. Users are responsible for evaluating the trustworthiness of programs before executing them.

Reports demonstrating unintended execution, incorrect enforcement of accepted language semantics, memory corruption, ownership violations, or unexpected access outside a documented operation's intended behavior are considered security-relevant.

Particular attention is given to vulnerabilities involving malformed source input, invalid intermediate representations, unsafe native interfaces, incorrect reference counting, use-after-free conditions, and compiler miscompilation affecting security-sensitive application behavior.

A failure to compile invalid source or an intentional runtime diagnostic does not independently constitute a security vulnerability. Security impact must be assessed in relation to the affected execution context and documented behavior.

## 5. Experimental Framework Security

SwiftAPI and SwiftUI are experimental components of the Hydrogen ecosystem.

SwiftAPI currently provides local HTTP application execution through native Hydrogen callbacks and an optional Rust-based web runtime. Its supported architecture includes request validation, response generation, dependency management, database operations, streaming, and browser integration.

The current framework is not represented as a hardened, universally production-ready web application platform.

Its documented loopback networking restrictions, synchronous native callback limitations, authentication boundaries, transport security limitations, and incomplete asynchronous execution model must be considered when assessing deployments.

Security reports involving these frameworks may include request validation bypasses, unintended data exposure, injection vulnerabilities, cross-site scripting, malicious multipart processing, incorrect dependency isolation, unauthorized state modifications, and resource exhaustion.

The absence of an unimplemented security capability does not independently constitute a vulnerability unless the implementation contradicts a documented security guarantee or creates an unintended security boundary violation.

## 6. Reporting a Vulnerability

Vulnerabilities should be submitted privately through the official Hydrogen repository's GitHub Security Advisory interface. In the repository, open **Security**, then **Report a vulnerability**.

Public issues, pull requests, discussions, and contribution channels must not be used to disclose unresolved security-sensitive information.

If private vulnerability reporting is unavailable, contact the project maintainer, `@thecodencoffee`, to establish an appropriate confidential communication channel. Public correspondence requesting a secure reporting method must not contain vulnerability details.

Do not include credentials, access tokens, private keys, personal information, production database contents, or other unrelated sensitive material when submitting a report.

## 7. Technical Reporting Requirements

Security reports should provide sufficient information for independent investigation and reproduction.

A complete report should contain:

- A technical description of the identified vulnerability.
- The affected component and relevant source location, where known.
- The affected Hydrogen release, Git commit, or development revision.
- Operating system, architecture, compiler configuration, and runtime feature selection.
- Relevant environmental prerequisites and attack conditions.
- A minimal reproducible `.hydro` program, request payload, configuration, or test case.
- The expected behavior and observed behavior.
- An explanation of the potential security impact.
- Relevant diagnostic output, stack traces, or execution evidence.
- Suggested mitigation or remediation, when available.

Proof-of-concept material should demonstrate the vulnerability using the minimum necessary functionality and should avoid unnecessary destructive effects.

Reports involving compiler-generated code should include the original Hydrogen source and, where relevant, the associated intermediate representation or generated LLVM output.

Reports involving SwiftAPI should identify the affected route configuration, request contract, runtime features, and relevant application lifecycle conditions.

Incomplete reports may require additional information before a security assessment can proceed.

## 8. Vulnerability Assessment

Reported vulnerabilities are evaluated according to their technical characteristics and demonstrated impact.

Assessment may consider exploitability, required privileges, user interaction, affected platforms, reachable execution paths, deployment conditions, and the consequences of successful exploitation.

The severity of a vulnerability is determined by its actual security implications rather than the number of affected source files or the apparent complexity of the underlying defect.

Particular priority may be assigned to vulnerabilities involving arbitrary code execution, memory corruption, unauthorized filesystem access, privilege escalation, authentication or authorization bypasses, sensitive information disclosure, and significant availability disruption.

Recognized vulnerability classification and severity standards, including CWE and CVSS, may be used where applicable.

Experimental status does not exclude an otherwise valid security vulnerability from investigation.

## 9. Security Response Process

The maintainers aim to acknowledge privately submitted vulnerability reports within seven business days.

Acknowledgement indicates receipt of a report and does not independently confirm its validity, severity, or acceptance.

Following initial review, the maintainers may reproduce the reported behavior, investigate its underlying cause, identify affected revisions, and determine whether the issue represents a security vulnerability or an ordinary implementation defect.

Confirmed vulnerabilities will be prioritized according to their assessed severity, exploitability, and impact.

Remediation timelines depend on the complexity of the affected subsystem, compatibility requirements, available verification environments, and maintainer capacity.

The project does not guarantee a fixed remediation deadline for every vulnerability. However, confirmed security issues will be handled with appropriate consideration of their impact.

## 10. Remediation and Regression Prevention

Security corrections should address the underlying cause of a vulnerability rather than merely suppressing its observable symptoms.

Where applicable, remediation must preserve accepted Hydrogen language semantics, maintain ownership correctness, respect existing native ABI contracts, and avoid introducing unrelated regressions.

Corrections should be accompanied by reproducible regression tests covering the identified failure condition.

Compiler-related security fixes should be verified through the relevant compilation stages and native execution paths.

Runtime-related corrections should include appropriate ownership, lifetime, error-handling, and resource-management verification.

SwiftAPI and SwiftUI corrections should be tested against representative native applications and relevant network or browser execution paths.

Security verification should distinguish between successful compilation, successful unit tests, and demonstrated correctness during actual native execution.

Platform-specific security guarantees must be supported by verification on the affected platform.

## 11. Dependency and Software Supply-Chain Security

The Hydrogen toolchain incorporates third-party dependencies through its Rust workspace, LLVM toolchain integration, optional database and HTTP runtime features, and editor development infrastructure.

Dependency versions are recorded through the repository's applicable lockfiles and dependency manifests.

Security reports involving dependencies should identify the affected package, version, relevant advisory where available, and the manner in which the vulnerable functionality is reachable from Hydrogen.

Dependency maintenance may include version updates, removal of vulnerable dependencies, configuration changes, or changes to the affected integration.

Reports involving compromised build artifacts, malicious dependency substitutions, unauthorized release modifications, repository workflow manipulation, or installation integrity are considered within the scope of software supply-chain security.

Where checksum manifests are provided, they support artifact integrity verification. They must not be interpreted as equivalent to cryptographically authenticated release signing.

The project does not claim a signed release infrastructure unless explicitly implemented and documented.

## 12. Coordinated Vulnerability Disclosure

The Hydrogen project encourages coordinated vulnerability disclosure.

Reporters are requested to maintain confidentiality while the maintainers investigate and develop appropriate remediation.

Public disclosure should be coordinated with the maintainers where reasonably possible, taking into consideration the severity of the vulnerability, remediation availability, and the potential risk to affected users.

Following remediation, a public security advisory may be issued containing relevant information such as:

- Affected components and versions.
- Vulnerability classification and severity.
- Technical security impact.
- Corrected releases or commits.
- Available mitigation measures.
- Reporter acknowledgement, subject to consent.

A CVE identifier may be requested through the appropriate advisory process when the vulnerability meets applicable identification requirements.

The project does not guarantee that every security report will result in a public advisory or CVE assignment.

## 13. Responsible Security Research

Security testing should be conducted using local installations, isolated environments, or systems for which the researcher has obtained authorization.

Researchers must avoid unauthorized access to third-party infrastructure, unnecessary collection of sensitive information, destructive testing against public services, and interference with repository or distribution availability.

Testing involving denial-of-service conditions, malicious source files, runtime corruption, or resource exhaustion should be performed within controlled environments.

Researchers should terminate testing when sufficient evidence has been obtained to demonstrate the reported vulnerability.

The project welcomes good-faith research conducted responsibly and with respect for the security, privacy, and availability of affected systems.

## 14. Reports Outside Security Scope

Ordinary implementation defects, unsupported language constructs, documented experimental limitations, formatting inconsistencies, feature requests, and performance concerns without demonstrated security impact should generally be reported through the standard issue tracker.

Intentional actions performed by trusted Hydrogen programs within their documented operating-system permissions are not independently considered vulnerabilities in the language.

Reports concerning third-party applications built using Hydrogen should be directed to their respective maintainers unless the underlying issue originates from the Hydrogen toolchain or officially maintained framework components.

A report may be reclassified as a non-security issue following technical assessment.

Where reasonably possible, the maintainers will communicate the reason for this determination.

## 15. Researcher Recognition

The Hydrogen project may acknowledge security researchers who contribute valid vulnerability reports and participate in responsible disclosure.

Public recognition is subject to the reporter's consent and the circumstances surrounding the disclosure.

The project does not currently operate a formal monetary bug bounty program, and vulnerability submission does not establish an entitlement to financial compensation.

## 16. Policy Maintenance

This security policy applies to the officially maintained Hydrogen repository and its associated project components.

The policy may be revised as the language matures, new runtime capabilities become available, additional platforms are supported, and security maintenance responsibilities evolve.

Changes to development maturity or planned capabilities do not independently establish new security guarantees.

The authoritative version of this policy is maintained in the official Hydrogen repository.

---

**Project:** Hydrogen Programming Language<br>
**Maintainer:** [thecodencoffee](https://github.com/thecodencoffee)  
**License:** MIT

---

[Hydrogen](README.md) · [Release procedure](docs/RELEASE.md)
